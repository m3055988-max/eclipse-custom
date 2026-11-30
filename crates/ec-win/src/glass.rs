//! Window backdrops (Mica / Acrylic) through the public DWM API.
//!
//! Only `DwmSetWindowAttribute` and `DwmExtendFrameIntoClientArea` are used;
//! nothing is injected into other processes. Reverting sets the backdrop back
//! to `DWMSBT_AUTO` (what Windows chooses) and the frame to zero margins.

use ec_core::glass::{wants_glass, GlassKind, GlassSettings};
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumWindows, GetAncestor, GetClassNameW, GetWindowThreadProcessId,
    IsWindowVisible, MsgWaitForMultipleObjects, PeekMessageW, PostThreadMessageW, TranslateMessage,
    EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, GA_ROOT, MSG, PM_REMOVE, QS_ALLINPUT,
    WINEVENT_OUTOFCONTEXT, WM_APP,
};

/// `DWM_SYSTEMBACKDROP_TYPE` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backdrop {
    Auto = 0,
    None = 1,
    Mica = 2,
    Acrylic = 3,
    Tabbed = 4,
}

/// Applies a backdrop (and optionally dark mode) to a window.
pub fn apply(hwnd: isize, backdrop: Backdrop, dark: bool, extend: bool) -> bool {
    let hwnd = HWND(hwnd as *mut _);
    let value = backdrop as i32;
    let dark = i32::from(dark);
    // SAFETY: documented attributes with correctly sized values.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const _,
            4,
        );
        if extend {
            let m = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
        }
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &value as *const i32 as *const _,
            4,
        )
        .is_ok()
    }
}

/// Puts a window back to what Windows chooses by itself.
pub fn revert(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut _);
    let value = Backdrop::Auto as i32;
    // SAFETY: documented attributes with correctly sized values.
    unsafe {
        let m = MARGINS::default();
        let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &value as *const i32 as *const _,
            4,
        );
    }
}

fn backdrop(kind: GlassKind) -> Backdrop {
    match kind {
        GlassKind::Mica => Backdrop::Mica,
        GlassKind::Acrylic => Backdrop::Acrylic,
        GlassKind::Tabbed => Backdrop::Tabbed,
    }
}

const WM_WAKE: u32 = WM_APP + 9;

thread_local! {
    static SHOWN: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    id_object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // OBJID_WINDOW = 0: the window itself, not a child object.
    if id_object == 0 && !hwnd.is_invalid() {
        SHOWN.with(|s| s.borrow_mut().push(hwnd.0 as isize));
    }
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: fills a fixed buffer.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn eligible(settings: &GlassSettings, hwnd: HWND) -> bool {
    // SAFETY: read-only queries; a stale handle just fails.
    unsafe {
        if GetAncestor(hwnd, GA_ROOT) != hwnd || !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Some(exe) = crate::apps::process_path(pid) else {
            return false;
        };
        wants_glass(&settings.apps, &exe, &class_of(hwnd))
    }
}

/// Applies glass to matching windows as they appear; reverts on change/stop.
pub struct GlassWatcher {
    tx: Sender<Option<GlassSettings>>,
    thread_id: Arc<AtomicU32>,
}

impl GlassWatcher {
    pub fn spawn() -> Self {
        let (tx, rx) = channel();
        let thread_id = Arc::new(AtomicU32::new(0));
        let id = thread_id.clone();
        std::thread::Builder::new()
            .name("ec-glass".into())
            .spawn(move || run(rx, id))
            .expect("failed to spawn glass thread");
        Self { tx, thread_id }
    }

    /// `None` = off (every window we touched is reverted).
    pub fn update(&self, settings: Option<GlassSettings>) {
        let _ = self.tx.send(settings);
        let id = self.thread_id.load(Ordering::Acquire);
        if id != 0 {
            // SAFETY: posting to a thread id is harmless if it is gone.
            unsafe {
                let _ = PostThreadMessageW(id, WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn all_windows() -> Vec<HWND> {
    let mut out: Vec<HWND> = Vec::new();
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut Vec below, alive during EnumWindows.
        unsafe { (*(lparam.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    // SAFETY: the callback only touches `out`.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

fn run(rx: Receiver<Option<GlassSettings>>, thread_id: Arc<AtomicU32>) {
    // SAFETY: plain query.
    thread_id.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
    let mut current: Option<GlassSettings> = None;
    let mut applied: HashSet<isize> = HashSet::new();
    let mut hook: Option<HWINEVENTHOOK> = None;

    let revert_all = |applied: &mut HashSet<isize>| {
        for h in applied.drain() {
            revert(h);
        }
    };

    loop {
        // Settings changes.
        let mut changed = false;
        loop {
            match rx.try_recv() {
                Ok(s) => {
                    current = s;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    revert_all(&mut applied);
                    return;
                }
            }
        }
        if changed {
            revert_all(&mut applied);
            match &current {
                Some(s) => {
                    if hook.is_none() {
                        // SAFETY: out-of-context hook delivered to this thread.
                        let h = unsafe {
                            SetWinEventHook(
                                EVENT_SYSTEM_FOREGROUND,
                                EVENT_OBJECT_SHOW,
                                None,
                                Some(on_event),
                                0,
                                0,
                                WINEVENT_OUTOFCONTEXT,
                            )
                        };
                        hook = (!h.is_invalid()).then_some(h);
                    }
                    for hwnd in all_windows() {
                        if eligible(s, hwnd)
                            && apply(hwnd.0 as isize, backdrop(s.kind), s.dark, s.extend_frame)
                        {
                            applied.insert(hwnd.0 as isize);
                        }
                    }
                }
                None => {
                    if let Some(h) = hook.take() {
                        // SAFETY: our own hook.
                        unsafe {
                            let _ = UnhookWinEvent(h);
                        }
                    }
                }
            }
        }

        // New windows.
        let shown = SHOWN.with(|s| std::mem::take(&mut *s.borrow_mut()));
        if let Some(s) = &current {
            for h in shown {
                if applied.contains(&h) {
                    continue;
                }
                let hwnd = HWND(h as *mut _);
                if eligible(s, hwnd) && apply(h, backdrop(s.kind), s.dark, s.extend_frame) {
                    applied.insert(h);
                }
            }
        }

        // Pump hook callbacks; with no hook this just waits for a wake.
        let mut msg = MSG::default();
        // SAFETY: standard pump and wait on this thread.
        unsafe {
            MsgWaitForMultipleObjects(None, false, 5000, QS_ALLINPUT);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // Forget windows that are gone.
        applied.retain(|&h| unsafe {
            windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(HWND(h as *mut _))).as_bool()
        });
    }
}

/// Where Windhawk is installed, if it is.
pub fn windhawk_path() -> Option<String> {
    let mut candidates = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(var) {
            candidates.push(format!(r"{base}\Windhawk\windhawk.exe"));
            candidates.push(format!(r"{base}\Programs\Windhawk\windhawk.exe"));
        }
    }
    candidates
        .into_iter()
        .find(|p| std::path::Path::new(p).is_file())
}

//! Background thread that observes the system and reports [`SystemSignals`].
//!
//! Event-driven where Windows offers events (foreground change, session lock,
//! display on/off) plus a cheap 1 s tick for things without events (fullscreen
//! toggles such as F11, battery saver). Each report is a full snapshot; the
//! consumer deduplicates.

use crate::process::{process_name, window_pid};
use ec_core::governor::{is_fullscreen, Rect, SystemSignals};
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, RegisterPowerSettingNotification, POWERBROADCAST_SETTING,
    SYSTEM_POWER_STATUS,
};
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClassNameW, GetForegroundWindow,
    GetMessageW, GetWindowLongW, GetWindowRect, IsIconic, IsZoomed, RegisterClassW, SetTimer,
    TranslateMessage, DEVICE_NOTIFY_WINDOW_HANDLE, EVENT_SYSTEM_FOREGROUND, GWL_STYLE, MSG,
    PBT_POWERSETTINGCHANGE, WINEVENT_OUTOFCONTEXT, WM_ENDSESSION, WM_POWERBROADCAST,
    WM_QUERYENDSESSION, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_CAPTION, WS_EX_TOOLWINDOW,
    WS_POPUP, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};

const TICK_MS: u32 = 1000;
const TIMER_ID: usize = 1;

type Callback = Box<dyn Fn(SystemSignals) + Send>;
type SessionEndCallback = Box<dyn Fn() + Send>;

struct Watcher {
    /// Shared so it can be called without holding the RefCell borrow.
    callback: std::rc::Rc<dyn Fn(SystemSignals)>,
    on_session_end: SessionEndCallback,
    own_pid: u32,
    session_locked: bool,
    display_off: bool,
}

thread_local! {
    // All Win32 callbacks below run on the watcher thread, so thread-local
    // state needs no locking.
    static WATCHER: RefCell<Option<Watcher>> = const { RefCell::new(None) };
}

/// Starts the watcher thread. `callback` is invoked on that thread on every
/// event and every second with a fresh snapshot. `on_session_end` runs when
/// Windows signs out, restarts or shuts down (the process is then terminated
/// without a normal exit, so this is the last chance to record a clean end).
pub fn spawn_system_watcher(
    callback: impl Fn(SystemSignals) + Send + 'static,
    on_session_end: impl Fn() + Send + 'static,
) {
    let callback: Callback = Box::new(callback);
    let on_session_end: SessionEndCallback = Box::new(on_session_end);
    std::thread::Builder::new()
        .name("ec-system-watcher".into())
        .spawn(move || {
            if let Err(e) = run(callback, on_session_end) {
                log::warn!("system watcher stopped: {e}");
            }
        })
        .expect("failed to spawn system watcher thread");
}

fn run(callback: Callback, on_session_end: SessionEndCallback) -> windows::core::Result<()> {
    WATCHER.with(|w| {
        *w.borrow_mut() = Some(Watcher {
            callback: std::rc::Rc::from(callback as Box<dyn Fn(SystemSignals)>),
            on_session_end,
            own_pid: unsafe { GetCurrentProcessId() },
            session_locked: false,
            display_off: false,
        })
    });

    // SAFETY: hidden window setup on this thread; every handle lives until
    // the process exits together with the thread. A hidden top-level window
    // (not message-only) is needed to receive WM_QUERYENDSESSION/WM_ENDSESSION.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("EclipseCustomSystemWatcher");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;

        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)?;
        // Sends the current display state immediately, then on every change.
        RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )?;
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        SetTimer(Some(hwnd), TIMER_ID, TICK_MS, None);

        report();

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => report(),
        // Allow the session to end; WM_ENDSESSION follows.
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION if wparam.0 != 0 => {
            WATCHER.with(|w| {
                if let Some(watcher) = w.borrow().as_ref() {
                    (watcher.on_session_end)();
                }
            });
            return LRESULT(0);
        }
        WM_WTSSESSION_CHANGE => {
            let locked = match wparam.0 as u32 {
                WTS_SESSION_LOCK => Some(true),
                WTS_SESSION_UNLOCK => Some(false),
                _ => None,
            };
            if let Some(locked) = locked {
                with_watcher(|w| w.session_locked = locked);
                report();
            }
        }
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE => {
            // SAFETY: for PBT_POWERSETTINGCHANGE lparam points to POWERBROADCAST_SETTING.
            let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
            if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                // 0 = off, 1 = on, 2 = dimmed (still visible).
                let off = setting.Data[0] == 0;
                with_watcher(|w| w.display_off = off);
                report();
            }
            return LRESULT(1);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    report();
}

fn with_watcher(f: impl FnOnce(&mut Watcher)) {
    WATCHER.with(|w| {
        if let Some(watcher) = w.borrow_mut().as_mut() {
            f(watcher);
        }
    });
}

thread_local! {
    /// A report is running; nested events only ask for one more round.
    static REPORTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static AGAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Collects a snapshot and hands it to the callback.
///
/// The callback may make calls that pump sent messages (SendMessage to the
/// shell, broadcasts), which can deliver another event to this thread while
/// it runs. So the RefCell is not borrowed during the callback, and a nested
/// report is turned into one more round afterwards instead of re-entering
/// the callback.
fn report() {
    if REPORTING.with(|r| r.replace(true)) {
        AGAIN.with(|a| a.set(true));
        return;
    }
    loop {
        AGAIN.with(|a| a.set(false));
        let snapshot = WATCHER.with(|w| {
            let guard = w.borrow();
            let watcher = guard.as_ref()?;
            let (foreground_process, foreground_fullscreen) = foreground_state(watcher.own_pid);
            Some((
                watcher.callback.clone(),
                SystemSignals {
                    foreground_process,
                    foreground_fullscreen,
                    session_locked: watcher.session_locked,
                    display_off: watcher.display_off,
                    battery_saver: battery_saver_on(),
                },
            ))
        });
        if let Some((callback, signals)) = snapshot {
            callback(signals);
        }
        if !AGAIN.with(|a| a.get()) {
            break;
        }
    }
    REPORTING.with(|r| r.set(false));
}

/// Desktop, taskbar, Alt+Tab / Task View, Start and Search cover the monitor
/// but are never "fullscreen apps".
const SHELL_CLASSES: [&str; 9] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "Windows.UI.Core.CoreWindow",
];

fn foreground_state(own_pid: u32) -> (Option<String>, bool) {
    // SAFETY: read-only queries on the foreground window; a stale handle only
    // makes the calls fail, which we treat as "not fullscreen".
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return (None, false);
        }
        let pid = window_pid(hwnd);
        if pid == own_pid {
            return (None, false);
        }
        let process = process_name(pid);

        let mut class = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if SHELL_CLASSES.contains(&class.as_str()) {
            return (process, false);
        }

        // Exclusive D3D fullscreen and presentation mode are reported by Windows directly.
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                return (process, true);
            }
        }

        if IsIconic(hwnd).as_bool() {
            return (process, false);
        }
        let mut window = RECT::default();
        if GetWindowRect(hwnd, &mut window).is_err() {
            return (process, false);
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return (process, false);
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let maximized_with_caption =
            IsZoomed(hwnd).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0;

        let full = is_fullscreen(
            to_rect(window),
            to_rect(info.rcMonitor),
            maximized_with_caption,
        );
        (process, full)
    }
}

fn to_rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn battery_saver_on() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills a plain struct.
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.SystemStatusFlag == 1
}

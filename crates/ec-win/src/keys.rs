//! A low-level keyboard hook that turns a lone press of the Win key into a
//! callback instead of the system Start menu. Win+<key> shortcuts (Win+E,
//! Win+D, Win+L…) are untouched. The hook lives on its own thread that does
//! nothing but pump messages, so typing never waits on other work.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_LWIN, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

/// An unassigned virtual key: pressing it while Win is held makes Windows see
/// a "Win+key" combination, so it does not open its own Start menu.
const MASK_KEY: u16 = 0xE8;

type Callback = Box<dyn Fn() + Send>;

thread_local! {
    static WIN_DOWN: Cell<bool> = const { Cell::new(false) };
    static OTHER: Cell<bool> = const { Cell::new(false) };
    static CALLBACK: RefCell<Option<Callback>> = const { RefCell::new(None) };
}

fn key(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL, lparam points to a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // Our own (and any other) injected keys pass through untouched.
        if k.flags.0 & LLKHF_INJECTED.0 == 0 {
            let msg = wparam.0 as u32;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let vk = k.vkCode as u16;
            if vk == VK_LWIN.0 || vk == VK_RWIN.0 {
                if down {
                    if !WIN_DOWN.with(|w| w.replace(true)) {
                        OTHER.with(|o| o.set(false));
                    }
                } else {
                    let lone = WIN_DOWN.with(|w| w.replace(false)) && !OTHER.with(|o| o.get());
                    if lone {
                        // Swallow this release and replay it after a mask key,
                        // so Windows sees "Win+mask" instead of a lone Win.
                        let inputs = [
                            key(MASK_KEY, KEYBD_EVENT_FLAGS(0)),
                            key(MASK_KEY, KEYEVENTF_KEYUP),
                            key(vk, KEYEVENTF_KEYUP),
                        ];
                        // SAFETY: sized array of keyboard inputs.
                        unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
                        CALLBACK.with(|c| {
                            if let Some(f) = c.borrow().as_ref() {
                                f();
                            }
                        });
                        return LRESULT(1);
                    }
                }
            } else if down && WIN_DOWN.with(|w| w.get()) {
                OTHER.with(|o| o.set(true));
            }
        }
    }
    // SAFETY: passes the event on to the next hook.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Active while alive; dropping it removes the hook and ends its thread.
pub struct WinKeyHook {
    thread_id: Arc<AtomicU32>,
    handle: Option<JoinHandle<()>>,
}

impl WinKeyHook {
    /// `on_press` runs on the hook thread for each lone Win press; keep it short.
    pub fn spawn(on_press: impl Fn() + Send + 'static) -> Self {
        let thread_id = Arc::new(AtomicU32::new(0));
        let id = thread_id.clone();
        let handle = std::thread::Builder::new()
            .name("ec-winkey".into())
            .spawn(move || {
                CALLBACK.with(|c| *c.borrow_mut() = Some(Box::new(on_press)));
                // SAFETY: hook installed and removed on this thread, which
                // pumps messages until WM_QUIT.
                unsafe {
                    let module = GetModuleHandleW(None).ok();
                    let h =
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module.map(|m| m.into()), 0);
                    id.store(GetCurrentThreadId(), Ordering::Release);
                    let Ok(h) = h else {
                        log::warn!("win key hook could not be installed");
                        return;
                    };
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    let _ = UnhookWindowsHookEx(h);
                }
            })
            .ok();
        Self { thread_id, handle }
    }
}

impl Drop for WinKeyHook {
    fn drop(&mut self) {
        let started = Instant::now();
        let mut id = self.thread_id.load(Ordering::Acquire);
        while id == 0 && started.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(5));
            id = self.thread_id.load(Ordering::Acquire);
        }
        if id != 0 {
            // SAFETY: posting to a thread id is harmless if it is gone.
            unsafe {
                let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

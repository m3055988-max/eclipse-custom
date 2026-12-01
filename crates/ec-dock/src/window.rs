//! The dock window: creation, input events, hit region and AppBar.

use std::cell::RefCell;
use std::sync::Once;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint,
    SetWindowRgn, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, RGN_OR,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    RegisterClassW, SetForegroundWindow, SetWindowPos, ShowWindow, TrackPopupMenu, HWND_TOPMOST,
    MF_GRAYED, MF_SEPARATOR, MF_STRING, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WM_APP, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

const CLASS_NAME: PCWSTR = w!("EclipseCustomDock");
const WM_MOUSELEAVE: u32 = 0x02A3;
/// AppBar notifications from the shell.
pub const WM_APPBAR: u32 = WM_APP + 8;
const ABN_POSCHANGED: usize = 1;
const ABN_FULLSCREENAPP: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Left(i32, i32),
    Middle(i32, i32),
    Right(i32, i32),
    /// Monitors, DPI or work area changed.
    Layout,
    Fullscreen(bool),
    PreviewEnter,
    PreviewLeave,
    /// Client coordinates inside the preview window.
    PreviewClick(i32, i32),
    Launcher(crate::launcher::LauncherInput),
}

thread_local! {
    static INPUT: RefCell<Vec<Input>> = const { RefCell::new(Vec::new()) };
    static TRACKING: RefCell<bool> = const { RefCell::new(false) };
}

pub fn take_input() -> Vec<Input> {
    INPUT.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

pub(crate) fn push(i: Input) {
    INPUT.with(|q| q.borrow_mut().push(i));
}

fn xy(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    ((v & 0xFFFF) as i16 as i32, (v >> 16) as i16 as i32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let tracking = TRACKING.with(|t| t.replace(true));
            if !tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: sized struct for our own window.
                let _ = unsafe { TrackMouseEvent(&mut tme) };
            }
            let (x, y) = xy(lparam);
            push(Input::Move(x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.replace(false));
            push(Input::Leave);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            // Capture so dragging an icon keeps reporting outside the dock.
            // SAFETY: our own window.
            unsafe { SetCapture(hwnd) };
            let (x, y) = xy(lparam);
            push(Input::Down(x, y));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            // SAFETY: releases our own capture.
            let _ = unsafe { ReleaseCapture() };
            let (x, y) = xy(lparam);
            push(Input::Left(x, y));
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let (x, y) = xy(lparam);
            push(Input::Middle(x, y));
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (x, y) = xy(lparam);
            push(Input::Right(x, y));
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            push(Input::Layout);
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_APPBAR => {
            match wparam.0 {
                ABN_POSCHANGED => push(Input::Layout),
                ABN_FULLSCREENAPP => push(Input::Fullscreen(lparam.0 != 0)),
                _ => {}
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: registering a class with a static name and wndproc.
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: CLASS_NAME,
                hCursor: windows::Win32::UI::WindowsAndMessaging::LoadCursorW(
                    None,
                    windows::Win32::UI::WindowsAndMessaging::IDC_ARROW,
                )
                .unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
    });
}

/// Every monitor as ([l, t, r, b], scale), the primary one first.
pub fn monitors() -> Vec<([i32; 4], f32)> {
    unsafe extern "system" fn collect(
        mon: windows::Win32::Graphics::Gdi::HMONITOR,
        _: windows::Win32::Graphics::Gdi::HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        // SAFETY: data is the &mut Vec below, alive during the enumeration.
        unsafe { (*(data.0 as *mut Vec<windows::Win32::Graphics::Gdi::HMONITOR>)).push(mon) };
        true.into()
    }
    let mut handles: Vec<windows::Win32::Graphics::Gdi::HMONITOR> = Vec::new();
    // SAFETY: the callback only touches `handles`.
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut handles as *mut _ as isize),
        );
    }
    let mut out: Vec<([i32; 4], f32, bool)> = handles
        .into_iter()
        .map(|mon| {
            // SAFETY: plain queries on a monitor handle from the enumeration.
            unsafe {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let _ = GetMonitorInfoW(mon, &mut info);
                let r = info.rcMonitor;
                let (mut dx, mut dy) = (96u32, 96u32);
                let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                (
                    [r.left, r.top, r.right, r.bottom],
                    dx as f32 / 96.0,
                    info.dwFlags & 1 != 0, // MONITORINFOF_PRIMARY
                )
            }
        })
        .collect();
    out.sort_by_key(|m| (!m.2, m.0[0], m.0[1]));
    let list: Vec<([i32; 4], f32)> = out.into_iter().map(|(r, s, _)| (r, s)).collect();
    if list.is_empty() {
        vec![primary_monitor()]
    } else {
        list
    }
}

/// Primary monitor rectangle [l, t, r, b] and its scale (1.0 = 96 dpi).
pub fn primary_monitor() -> ([i32; 4], f32) {
    // SAFETY: plain queries.
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(mon, &mut info);
        let r = info.rcMonitor;
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        ([r.left, r.top, r.right, r.bottom], dx as f32 / 96.0)
    }
}

pub struct DockWindow {
    pub hwnd: HWND,
}

impl DockWindow {
    pub fn new(rect: [i32; 4]) -> windows::core::Result<Self> {
        register_class();
        let [l, t, r, b] = rect;
        // SAFETY: creates our own window; destroyed in Drop.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                CLASS_NAME,
                w!("Eclipse Custom dock"),
                WS_POPUP,
                l,
                t,
                r - l,
                b - t,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            Ok(Self { hwnd })
        }
    }

    pub fn raw(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn place(&self, rect: [i32; 4]) {
        let [l, t, r, b] = rect;
        // SAFETY: our own window.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                l,
                t,
                r - l,
                b - t,
                SWP_NOACTIVATE,
            );
        }
    }

    /// Back on top of other topmost windows, without moving or activating.
    pub fn raise(&self) {
        // SAFETY: our own window.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }

    pub fn show(&self, on: bool) {
        // SAFETY: our own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    /// Clicks outside these rectangles go to the windows below.
    /// `rounded`: (rect, corner radius); `plain`: rects.
    pub fn set_region(&self, rounded: &[(RECT, i32)], plain: &[RECT]) {
        // SAFETY: GDI region calls; the final region is owned by the system
        // after SetWindowRgn, temporaries are deleted.
        unsafe {
            let total = CreateRectRgn(0, 0, 0, 0);
            for (r, radius) in rounded {
                let part = CreateRoundRectRgn(
                    r.left,
                    r.top,
                    r.right + 1,
                    r.bottom + 1,
                    radius * 2,
                    radius * 2,
                );
                CombineRgn(Some(total), Some(total), Some(part), RGN_OR);
                let _ = DeleteObject(part.into());
            }
            for r in plain {
                let part = CreateRectRgn(r.left, r.top, r.right, r.bottom);
                CombineRgn(Some(total), Some(total), Some(part), RGN_OR);
                let _ = DeleteObject(part.into());
            }
            SetWindowRgn(self.hwnd, Some(total), true);
        }
    }

    /// Shows a context menu at the cursor; returns the chosen id (0 = none).
    /// Items: (id, text, enabled); id 0 = separator.
    pub fn menu(&self, items: &[(u32, String, bool)], x: i32, y: i32) -> u32 {
        // SAFETY: menu lives for this call only.
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return 0;
            };
            let mut texts: Vec<Vec<u16>> = Vec::new();
            for (id, text, enabled) in items {
                if *id == 0 {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    continue;
                }
                texts.push(text.encode_utf16().chain(Some(0)).collect());
                let flags = if *enabled {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                };
                let _ = AppendMenuW(
                    menu,
                    flags,
                    *id as usize,
                    PCWSTR(texts.last().map_or(std::ptr::null(), |t| t.as_ptr())),
                );
            }
            // Required so the menu closes when clicking elsewhere.
            let _ = SetForegroundWindow(self.hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN,
                x,
                y,
                None,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            chosen.0 as u32
        }
    }
}

impl Drop for DockWindow {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

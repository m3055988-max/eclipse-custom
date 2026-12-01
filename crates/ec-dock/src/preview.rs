//! Live window previews above a dock icon (DWM thumbnails).

use crate::window::{push, Input};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Once;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmRegisterThumbnail, DwmSetWindowAttribute, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_THUMBNAIL_PROPERTIES,
    DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, SelectObject,
    SetBkMode, SetTextColor, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, LoadCursorW, RegisterClassW,
    ShowWindow, IDC_HAND, SW_SHOWNOACTIVATE, WM_DESTROY, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const CLASS_NAME: PCWSTR = w!("EclipseCustomDockPreview");
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Title rectangles and texts of one preview window.
type Titles = Vec<(RECT, Vec<u16>)>;

thread_local! {
    /// Titles to paint per preview window.
    static TITLES: RefCell<HashMap<isize, Titles>> = RefCell::new(HashMap::new());
    static TRACKING: RefCell<bool> = const { RefCell::new(false) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            if !TRACKING.with(|t| t.replace(true)) {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: sized struct for our own window.
                let _ = unsafe { TrackMouseEvent(&mut tme) };
            }
            push(Input::PreviewEnter);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.replace(false));
            push(Input::PreviewLeave);
            LRESULT(0)
        }
        // A preview destroyed under the pointer never gets WM_MOUSELEAVE; without
        // this reset no later preview would track the mouse again.
        WM_DESTROY => {
            TRACKING.with(|t| t.replace(false));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let v = lparam.0 as u32;
            push(Input::PreviewClick(
                (v & 0xFFFF) as i16 as i32,
                (v >> 16) as i16 as i32,
            ));
            LRESULT(0)
        }
        WM_PAINT => {
            // SAFETY: standard paint cycle on our own window.
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0x00F5F3F2));
                let font = CreateFontW(
                    -15,
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    Default::default(),
                    Default::default(),
                    Default::default(),
                    Default::default(),
                    0,
                    w!("Segoe UI Variable Text"),
                );
                let old = SelectObject(dc, font.into());
                TITLES.with(|t| {
                    if let Some(items) = t.borrow_mut().get_mut(&(hwnd.0 as isize)) {
                        for (rect, text) in items.iter_mut() {
                            DrawTextW(
                                dc,
                                text,
                                rect,
                                DT_LEFT
                                    | DT_VCENTER
                                    | DT_SINGLELINE
                                    | DT_END_ELLIPSIS
                                    | DT_NOPREFIX,
                            );
                        }
                    }
                });
                SelectObject(dc, old);
                let _ = DeleteObject(font.into());
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: class with a static name, wndproc and a solid background.
        unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
                lpszClassName: CLASS_NAME,
                hbrBackground: CreateSolidBrush(COLORREF(0x0020120E)),
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
    });
}

pub struct Preview {
    hwnd: HWND,
    /// Source window, thumbnail handle, destination rect (client coords).
    thumbs: Vec<(isize, isize, RECT)>,
    pub key: String,
}

impl Preview {
    /// Opens previews of `windows` centered on `anchor` (screen point at the
    /// dock-side edge of the preview), growing away from the dock edge.
    pub fn open(
        key: &str,
        windows: &[(isize, String)],
        anchor: (i32, i32),
        bottom: bool,
        left: bool,
        scale: f32,
    ) -> Option<Self> {
        register_class();
        let pad = (10.0 * scale) as i32;
        let title_h = (24.0 * scale) as i32;
        let (max_w, max_h) = (240.0 * scale, 150.0 * scale);
        let mut sizes = Vec::new();
        for (hwnd, _) in windows.iter().take(5) {
            sizes.push((*hwnd, thumb_size(*hwnd, max_w, max_h)));
        }
        if sizes.is_empty() {
            return None;
        }
        let total_w: i32 = sizes.iter().map(|(_, s)| s.0 + pad).sum::<i32>() + pad;
        let row_h = sizes.iter().map(|(_, s)| s.1).max().unwrap_or(0);
        let total_h = pad + title_h + row_h + pad;
        let (ax, ay) = anchor;
        let (x, y) = if bottom {
            (ax - total_w / 2, ay - total_h)
        } else if left {
            (ax, ay - total_h / 2)
        } else {
            (ax - total_w, ay - total_h / 2)
        };
        // SAFETY: our own popup, destroyed in Drop.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!("Eclipse Custom preview"),
                WS_POPUP,
                x,
                y,
                total_w,
                total_h,
                None,
                None,
                Some(GetModuleHandleW(None).ok()?.into()),
                None,
            )
            .ok()?;
            let round: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const u32 as *const _,
                4,
            );
            let mut thumbs = Vec::new();
            let mut titles = Vec::new();
            let mut cx = pad;
            for ((src, (w, h)), (_, title)) in sizes.iter().zip(windows) {
                let dest = RECT {
                    left: cx,
                    top: pad + title_h + (row_h - h) / 2,
                    right: cx + w,
                    bottom: pad + title_h + (row_h - h) / 2 + h,
                };
                titles.push((
                    RECT {
                        left: cx,
                        top: pad,
                        right: cx + w,
                        bottom: pad + title_h - (4.0 * scale) as i32,
                    },
                    title.encode_utf16().collect(),
                ));
                if let Ok(thumb) = DwmRegisterThumbnail(hwnd, HWND(*src as *mut _)) {
                    let props = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_RECTDESTINATION
                            | DWM_TNP_VISIBLE
                            | DWM_TNP_SOURCECLIENTAREAONLY,
                        rcDestination: dest,
                        fVisible: true.into(),
                        fSourceClientAreaOnly: false.into(),
                        ..Default::default()
                    };
                    let _ = DwmUpdateThumbnailProperties(thumb, &props);
                    thumbs.push((*src, thumb, dest));
                }
                cx += w + pad;
            }
            TITLES.with(|t| t.borrow_mut().insert(hwnd.0 as isize, titles));
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Some(Self {
                hwnd,
                thumbs,
                key: key.to_string(),
            })
        }
    }

    /// The source window under a client point.
    /// Whether a screen point is over the preview window.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let mut r = RECT::default();
        // SAFETY: our own live window.
        unsafe { GetWindowRect(self.hwnd, &mut r) }.is_ok()
            && x >= r.left
            && x < r.right
            && y >= r.top
            && y < r.bottom
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<isize> {
        self.thumbs
            .iter()
            .find(|(_, _, r)| x >= r.left && x < r.right && y >= r.top - 30 && y < r.bottom)
            .map(|(src, _, _)| *src)
    }
}

fn thumb_size(hwnd: isize, max_w: f32, max_h: f32) -> (i32, i32) {
    // SAFETY: temporary registration only to read the source size is not
    // possible without a destination; use the window rect instead.
    let mut r = RECT::default();
    let ok = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(HWND(hwnd as *mut _), &mut r)
    };
    let (w, h) = if ok.is_ok() && r.right > r.left && r.bottom > r.top {
        ((r.right - r.left) as f32, (r.bottom - r.top) as f32)
    } else {
        (16.0, 10.0)
    };
    let k = (max_w / w).min(max_h / h);
    ((w * k).max(40.0) as i32, (h * k).max(30.0) as i32)
}

impl Drop for Preview {
    fn drop(&mut self) {
        // SAFETY: our own thumbnails and window.
        unsafe {
            for (_, thumb, _) in &self.thumbs {
                let _ = DwmUnregisterThumbnail(*thumb);
            }
            TITLES.with(|t| t.borrow_mut().remove(&(self.hwnd.0 as isize)));
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

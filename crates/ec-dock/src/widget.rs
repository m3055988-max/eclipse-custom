//! Discord companion widget: a small liquid-glass card in a screen corner that
//! shows what Discord currently shows (game, details, state, timer). A click
//! switches to the next preset; a right click lists presets and options.
//! It is our own window — the Discord client is never touched.

use crate::gfx::{rect, rounded, Gfx};
use crate::render::color;
use crate::window::primary_monitor;
use ec_core::presence::{format_clock, WidgetCard};
use ec_core::settings::WidgetCorner;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Once};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, LoadCursorW, MsgWaitForMultipleObjects, PeekMessageW,
    PostThreadMessageW, RegisterClassW, SetForegroundWindow, SetWindowPos, ShowWindow,
    TrackPopupMenu, TranslateMessage, HWND_TOPMOST, IDC_HAND, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MSG, PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SW_SHOWNOACTIVATE, TPM_RETURNCMD, WM_APP,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const CLASS_NAME: PCWSTR = w!("EclipseCustomDiscordWidget");
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_WAKE: u32 = WM_APP + 11;

const W: f32 = 340.0;
const H: f32 = 108.0;
const PAD: f32 = 16.0;
const TILE: f32 = 64.0;
const RADIUS: f32 = 22.0;
const MARGIN: f32 = 18.0;
/// Room left for the dock at the bottom edge.
const DOCK_ROOM: f32 = 96.0;

const CORONA: u32 = 0xFFB547;
const NAVY: u32 = 0x0E1220;

/// Localized widget texts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WidgetLabels {
    /// Contains `{t}`.
    pub elapsed: String,
    /// Contains `{t}`.
    pub left: String,
    pub settings: String,
    pub hide: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WidgetConfig {
    pub visible: bool,
    pub corner: WidgetCorner,
    pub card: WidgetCard,
    /// Shown instead of the timer, e.g. "Waiting for Discord…".
    pub status: Option<String>,
    /// (id, name) of every preset, and the selected id.
    pub presets: Vec<(String, String)>,
    pub selected: String,
    pub labels: WidgetLabels,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WidgetEvent {
    Next,
    Select(String),
    Hide,
    OpenSettings,
}

pub type WidgetSink = Arc<dyn Fn(WidgetEvent) + Send + Sync>;

/// Handle to the widget thread.
pub struct Widget {
    tx: Sender<WidgetConfig>,
    thread_id: Arc<AtomicU32>,
}

impl Widget {
    pub fn spawn(sink: WidgetSink) -> Self {
        let (tx, rx) = channel();
        let thread_id = Arc::new(AtomicU32::new(0));
        let id = thread_id.clone();
        std::thread::Builder::new()
            .name("ec-discord-widget".into())
            .spawn(move || run(rx, id, sink))
            .expect("failed to spawn widget thread");
        Self { tx, thread_id }
    }

    pub fn update(&self, config: WidgetConfig) {
        let _ = self.tx.send(config);
        let id = self.thread_id.load(Ordering::Acquire);
        if id != 0 {
            // SAFETY: posting to a thread id is harmless if it is gone.
            unsafe {
                let _ = PostThreadMessageW(id, WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum In {
    Move,
    Leave,
    Left,
    Right,
}

thread_local! {
    static INPUT: RefCell<Vec<In>> = const { RefCell::new(Vec::new()) };
    static TRACKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn push(i: In) {
    INPUT.with(|q| q.borrow_mut().push(i));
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
                push(In::Move);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.set(false));
            push(In::Leave);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            push(In::Left);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            push(In::Right);
            LRESULT(0)
        }
        // SAFETY: default handling for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: class with a static name and wndproc.
        unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
                lpszClassName: CLASS_NAME,
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
    });
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

struct Card {
    hwnd: HWND,
    gfx: Gfx,
    s: f32,
    rect: [i32; 4],
    small: IDWriteTextFormat,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    hover: bool,
}

impl Card {
    fn new(corner: WidgetCorner) -> Result<Self> {
        register_class();
        let (monitor, s) = primary_monitor();
        let rect = place(corner, monitor, s);
        let [l, t, r, b] = rect;
        // SAFETY: creates our own window; destroyed in Drop.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                CLASS_NAME,
                w!("Eclipse Custom Discord widget"),
                WS_POPUP,
                l,
                t,
                r - l,
                b - t,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        let gfx = match Gfx::new(hwnd, (r - l) as u32, (b - t) as u32) {
            Ok(g) => g,
            Err(e) => {
                // SAFETY: our own window.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(e);
            }
        };
        let font = w!("Segoe UI Variable Text");
        let small = gfx.format(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 11.0 * s)?;
        let title = gfx.format(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 15.0 * s)?;
        let body = gfx.format(font, DWRITE_FONT_WEIGHT_NORMAL, 12.5 * s)?;
        // SAFETY: format setters on formats we own.
        unsafe {
            for f in [&small, &title, &body] {
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let sign = gfx.dwrite.CreateEllipsisTrimmingSign(f)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                f.SetTrimming(&trimming, &sign)?;
            }
            let rgn = CreateRoundRectRgn(
                0,
                0,
                r - l + 1,
                b - t + 1,
                (RADIUS * s * 2.0) as i32,
                (RADIUS * s * 2.0) as i32,
            );
            SetWindowRgn(hwnd, Some(rgn), true);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(Self {
            hwnd,
            gfx,
            s,
            rect,
            small,
            title,
            body,
            hover: false,
        })
    }

    fn keep_on_top(&self) {
        let [l, t, r, b] = self.rect;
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

    fn draw(&self, c: &WidgetConfig) -> Result<()> {
        let s = self.s;
        let g = &self.gfx;
        let (w, h) = (W * s, H * s);
        let white = |a: f32| color(0xF4F5F8, a);
        // SAFETY: all resources belong to this context and thread.
        unsafe {
            g.ctx.SetTarget(&g.target);
            g.ctx.BeginDraw();
            g.ctx.Clear(Some(&D2D1_COLOR_F::default()));

            let panel = rect(0.0, 0.0, w, h);
            let radius = RADIUS * s;
            let tint = g.linear(
                (0.0, 0.0),
                (0.0, h),
                &[(0.0, color(0x1C2542, 0.86)), (1.0, color(NAVY, 0.92))],
            )?;
            g.ctx.FillRoundedRectangle(&rounded(panel, radius), &tint);
            let glow = g.radial(
                (w * 0.1, h),
                (w * 0.5, h * 0.9),
                &[(0.0, color(CORONA, 0.16)), (1.0, color(CORONA, 0.0))],
            )?;
            g.ctx.FillRoundedRectangle(&rounded(panel, radius), &glow);
            g.glass(
                panel,
                radius,
                s,
                if self.hover { 1.6 } else { 1.0 },
                1.0,
                1.0,
            )?;

            // Icon tile with the Eclipse mark.
            let tile = rect(
                PAD * s,
                (H - TILE) / 2.0 * s,
                (PAD + TILE) * s,
                (H + TILE) / 2.0 * s,
            );
            g.glass(tile, 16.0 * s, s, 1.4, 0.8, 1.0)?;
            g.logo(
                (tile.left + tile.right) / 2.0,
                (tile.top + tile.bottom) / 2.0,
                TILE * s * 0.72,
                1.0,
            )?;

            let x = (PAD + TILE + 14.0) * s;
            let right = w - PAD * s;
            let mut y = 13.0 * s;
            let mut line = |text: &str, f: &IDWriteTextFormat, a: D2D1_COLOR_F, height: f32| {
                let r = rect(x, y, right, y + height * s);
                if let Ok(b) = g.solid(a) {
                    g.text(text, f, r, &b);
                }
                y += height * s;
            };
            line(
                &format!("DISCORD · {}", c.card.preset).to_uppercase(),
                &self.small,
                color(CORONA, 0.9),
                17.0,
            );
            line(&c.card.title, &self.title, white(1.0), 21.0);
            if let Some(d) = &c.card.details {
                line(d, &self.body, white(0.85), 18.0);
            }
            if let Some(st) = &c.card.state {
                line(st, &self.body, white(0.68), 18.0);
            }
            let t = now();
            let tail = if let Some(status) = &c.status {
                Some((status.clone(), white(0.55)))
            } else if let Some(end) = c.card.end.filter(|&e| e > t) {
                Some((
                    c.labels.left.replace("{t}", &format_clock(end - t)),
                    color(CORONA, 1.0),
                ))
            } else {
                c.card.start.map(|st| {
                    (
                        c.labels
                            .elapsed
                            .replace("{t}", &format_clock(t.saturating_sub(st))),
                        color(CORONA, 1.0),
                    )
                })
            };
            if let Some((text, col)) = tail {
                line(&text, &self.body, col, 18.0);
            }

            let end = g.ctx.EndDraw(None, None);
            g.ctx.SetTarget(None);
            end?;
            g.swapchain.Present(1, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }

    fn menu(&self, c: &WidgetConfig) -> Option<WidgetEvent> {
        const SETTINGS: usize = 1;
        const HIDE: usize = 2;
        const PRESET0: usize = 100;
        let mut pt = POINT::default();
        // SAFETY: popup menu owned by this call; our own window.
        let cmd = unsafe {
            let _ = GetCursorPos(&mut pt);
            let menu = CreatePopupMenu().ok()?;
            let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
            for (i, (id, name)) in c.presets.iter().enumerate() {
                let flags = if *id == c.selected {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                let text = wide(name);
                let _ = AppendMenuW(menu, flags, PRESET0 + i, PCWSTR(text.as_ptr()));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let settings = wide(&c.labels.settings);
            let _ = AppendMenuW(menu, MF_STRING, SETTINGS, PCWSTR(settings.as_ptr()));
            let hide = wide(&c.labels.hide);
            let _ = AppendMenuW(menu, MF_STRING, HIDE, PCWSTR(hide.as_ptr()));
            // The menu closes on outside clicks only if our window is in front.
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD, pt.x, pt.y, None, self.hwnd, None);
            let _ = DestroyMenu(menu);
            cmd.0 as usize
        };
        match cmd {
            0 => None,
            SETTINGS => Some(WidgetEvent::OpenSettings),
            HIDE => Some(WidgetEvent::Hide),
            n if n >= PRESET0 => c
                .presets
                .get(n - PRESET0)
                .map(|(id, _)| WidgetEvent::Select(id.clone())),
            _ => None,
        }
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        // SAFETY: our own window.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Window rect in a monitor corner (bottom corners leave room for the dock).
fn place(corner: WidgetCorner, monitor: [i32; 4], s: f32) -> [i32; 4] {
    let [ml, mt, mr, mb] = monitor.map(|v| v as f32);
    let (w, h, m) = (W * s, H * s, MARGIN * s);
    let x = match corner {
        WidgetCorner::TopLeft | WidgetCorner::BottomLeft => ml + m,
        _ => mr - m - w,
    };
    let y = match corner {
        WidgetCorner::TopLeft | WidgetCorner::TopRight => mt + m,
        _ => mb - m - DOCK_ROOM * s - h,
    };
    [x as i32, y as i32, (x + w) as i32, (y + h) as i32]
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: standard message pump for this thread.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn run(rx: Receiver<WidgetConfig>, thread_id: Arc<AtomicU32>, sink: WidgetSink) {
    // SAFETY: plain query.
    thread_id.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
    let mut config = WidgetConfig::default();
    let mut card: Option<Card> = None;
    let mut last_second = 0u64;
    loop {
        let mut changed = false;
        loop {
            match rx.try_recv() {
                Ok(c) => {
                    if c.corner != config.corner {
                        card = None; // recreated in the new corner
                    }
                    changed |= c != config;
                    config = c;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        if !config.visible {
            card = None;
            match rx.recv() {
                Ok(c) => {
                    config = c;
                    continue;
                }
                Err(_) => return,
            }
        }
        if card.is_none() {
            match Card::new(config.corner) {
                Ok(c) => {
                    card = Some(c);
                    changed = true;
                }
                Err(e) => {
                    log::warn!("discord widget: could not create the window: {e}");
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                }
            }
        }
        pump();
        let Some(c) = card.as_mut() else {
            continue;
        };
        for input in INPUT.with(|q| std::mem::take(&mut *q.borrow_mut())) {
            match input {
                In::Move => {
                    c.hover = true;
                    changed = true;
                }
                In::Leave => {
                    c.hover = false;
                    changed = true;
                }
                In::Left => sink(WidgetEvent::Next),
                In::Right => {
                    if let Some(e) = c.menu(&config) {
                        sink(e);
                    }
                    c.hover = false;
                    changed = true;
                }
            }
        }
        let t = now();
        if changed || t != last_second {
            last_second = t;
            if t % 10 == 0 {
                c.keep_on_top();
            }
            if let Err(e) = c.draw(&config) {
                log::warn!("discord widget: draw failed: {e}");
                card = None;
                continue;
            }
        }
        // Wake for the next second (timer) or any message.
        let ms = 1000
            - (SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_millis())
                .unwrap_or(0))
            .min(999);
        // SAFETY: waits for input messages or the timeout.
        unsafe {
            MsgWaitForMultipleObjects(None, false, ms.max(10), QS_ALLINPUT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_leave_room_for_the_dock_at_the_bottom() {
        let m = [0, 0, 1920, 1080];
        let tr = place(WidgetCorner::TopRight, m, 1.0);
        assert_eq!(tr, [1920 - 18 - 340, 18, 1920 - 18, 18 + 108]);
        let bl = place(WidgetCorner::BottomLeft, m, 1.0);
        assert_eq!(bl[0], 18);
        assert_eq!(bl[3], 1080 - 18 - 96);
    }
}

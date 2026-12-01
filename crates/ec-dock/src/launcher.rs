//! The Start launcher: a liquid-glass panel that grows out of the dock's
//! Start button, with search and a grid of every installed app.
//!
//! The window gets the system acrylic backdrop (real blur of what is behind
//! it); on top of it Direct2D draws the glass tint, a specular rim and the
//! content into a composition swap chain. Opening animates the window rect
//! from the Start icon to its final place with a slight overshoot, while the
//! visual is scaled to match, so the panel "pours" out of the dock.

use crate::catalog::Catalog;
use crate::gfx::{inside, rect, rounded, Gfx};
use crate::render::color;
use crate::window::{push, Input};
use crate::DockLabels;
use ec_core::dock::DockPosition;
use std::collections::HashMap;
use std::sync::Once;
use std::time::Instant;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_PROPERTIES1, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::Graphics::Gdi::{ClientToScreen, CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_LEFT, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    LoadCursorW, RegisterClassW, SetWindowPos, ShowWindow, TrackPopupMenu, HWND_TOPMOST, IDC_ARROW,
    MF_STRING, SWP_NOACTIVATE, SW_SHOW, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN,
    WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WNDCLASSW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_numerics::Matrix3x2;

const CLASS_NAME: PCWSTR = w!("EclipseCustomLauncher");
const WM_MOUSELEAVE: u32 = 0x02A3;

// Layout in logical pixels (multiplied by the monitor scale).
const W: f32 = 700.0;
const H: f32 = 640.0;
const PAD: f32 = 28.0;
const SEARCH_H: f32 = 46.0;
const COLS: usize = 6;
const CELL_H: f32 = 108.0;
const ICON: f32 = 54.0;
const BAR_H: f32 = 62.0;
const RADIUS: f32 = 30.0;
const GAP: f32 = 14.0;

const OPEN_SECS: f32 = 0.36;
const CLOSE_SECS: f32 = 0.17;

const NAVY: u32 = 0x0E1220;
const CORONA: u32 = 0xFFB547;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LauncherInput {
    Char(u16),
    Key(u32),
    Move(i32, i32),
    Click(i32, i32),
    Wheel(i32),
    Leave,
    Deactivate,
}

/// What the dock should do after an input.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    None,
    Close,
    Launch(String),
    Run(&'static str, &'static str),
    OpenApp,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    App(usize),
    Eclipse,
    Settings,
    Power,
}

thread_local! {
    static TRACKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn launcher(i: LauncherInput) {
    push(Input::Launcher(i));
}

fn xy(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    ((v & 0xFFFF) as i16 as i32, (v >> 16) as i16 as i32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CHAR => {
            launcher(LauncherInput::Char(wparam.0 as u16));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            launcher(LauncherInput::Key(wparam.0 as u32));
            LRESULT(0)
        }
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
            let (x, y) = xy(lparam);
            launcher(LauncherInput::Move(x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.set(false));
            launcher(LauncherInput::Leave);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lparam);
            launcher(LauncherInput::Click(x, y));
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            launcher(LauncherInput::Wheel((wparam.0 >> 16) as u16 as i16 as i32));
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                launcher(LauncherInput::Deactivate);
            }
            // SAFETY: default handling for our own window.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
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
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
    });
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Ease-out with a small overshoot: the panel "pours" past its size and settles.
fn ease_out_back(t: f32) -> f32 {
    let c1 = 1.25;
    let c3 = c1 + 1.0;
    let x = t - 1.0;
    1.0 + c3 * x * x * x + c1 * x * x
}

struct Fonts {
    search: IDWriteTextFormat,
    title: IDWriteTextFormat,
    name: IDWriteTextFormat,
    glyph: IDWriteTextFormat,
    empty: IDWriteTextFormat,
}

pub struct Launcher {
    hwnd: HWND,
    gfx: Gfx,
    fonts: Fonts,
    icons: HashMap<String, Option<ID2D1Bitmap1>>,
    labels: DockLabels,
    s: f32,
    /// Start icon on screen and the final window rect.
    from: [f32; 4],
    to: [f32; 4],
    opened: Instant,
    closing: Option<Instant>,
    query: String,
    results: Vec<usize>,
    selected: usize,
    scroll: f32,
    hover: Option<Hit>,
    pointer: Option<(f32, f32)>,
    dirty: bool,
    /// Placed at exactly the final rect after the opening animation.
    settled: bool,
    /// Caret blink phase last drawn.
    blink_phase: u128,
}

impl Launcher {
    /// Opens the launcher growing out of `from` (the Start icon, screen px).
    pub fn open(
        from: [f32; 4],
        monitor: [i32; 4],
        position: DockPosition,
        scale: f32,
        labels: DockLabels,
        catalog: &Catalog,
    ) -> Result<Self> {
        register_class();
        let s = scale;
        let (w, h) = (W * s, H * s);
        let [ml, mt, mr, mb] = monitor.map(|v| v as f32);
        let margin = 12.0 * s;
        let (cx, cy) = ((from[0] + from[2]) / 2.0, (from[1] + from[3]) / 2.0);
        let (x, y) = match position {
            DockPosition::Bottom => (cx - w / 2.0, from[1] - GAP * s * 1.6 - h),
            DockPosition::Left => (from[2] + GAP * s * 1.6, cy - h / 2.0),
            DockPosition::Right => (from[0] - GAP * s * 1.6 - w, cy - h / 2.0),
        };
        let x = x.clamp(ml + margin, (mr - margin - w).max(ml + margin));
        let y = y.clamp(mt + margin, (mb - margin - h).max(mt + margin));
        let to = [x, y, x + w, y + h];

        // SAFETY: creates our own window; destroyed in Drop.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS_NAME,
                w!("Eclipse Custom Start"),
                WS_POPUP,
                from[0] as i32,
                from[1] as i32,
                (from[2] - from[0]).max(1.0) as i32,
                (from[3] - from[1]).max(1.0) as i32,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        // Real blur of what is behind: the system acrylic backdrop.
        // SAFETY: documented attributes on our own window.
        unsafe {
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const _,
                4,
            );
            let backdrop = DWMSBT_TRANSIENTWINDOW;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as *const _,
                4,
            );
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
        let gfx = match Gfx::new(hwnd, w as u32, h as u32) {
            Ok(g) => g,
            Err(e) => {
                // SAFETY: our own window.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(e);
            }
        };
        let fonts = Fonts {
            search: gfx.format(
                w!("Segoe UI Variable Text"),
                DWRITE_FONT_WEIGHT_NORMAL,
                16.0 * s,
            )?,
            title: gfx.format(
                w!("Segoe UI Variable Text"),
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                13.0 * s,
            )?,
            name: gfx.format(
                w!("Segoe UI Variable Text"),
                DWRITE_FONT_WEIGHT_NORMAL,
                12.5 * s,
            )?,
            glyph: gfx.format(
                w!("Segoe Fluent Icons"),
                DWRITE_FONT_WEIGHT_NORMAL,
                17.0 * s,
            )?,
            empty: gfx.format(
                w!("Segoe UI Variable Text"),
                DWRITE_FONT_WEIGHT_NORMAL,
                14.0 * s,
            )?,
        };
        // SAFETY: format setters on formats we own.
        unsafe {
            for f in [&fonts.search, &fonts.title] {
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            }
            for f in [&fonts.glyph, &fonts.empty] {
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            fonts.name.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            fonts.name.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let sign = gfx.dwrite.CreateEllipsisTrimmingSign(&fonts.name)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            fonts.name.SetTrimming(&trimming, &sign)?;
        }

        let mut me = Self {
            hwnd,
            gfx,
            fonts,
            icons: HashMap::new(),
            labels,
            s,
            from,
            to,
            opened: Instant::now(),
            closing: None,
            query: String::new(),
            results: catalog.search(""),
            selected: 0,
            scroll: 0.0,
            hover: None,
            pointer: None,
            dirty: true,
            settled: false,
            blink_phase: 0,
        };
        me.place(0.0);
        // SAFETY: our own window.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        ec_win::apps::force_foreground(hwnd.0 as isize);
        Ok(me)
    }

    /// Takes the keyboard focus back (after the system Start was closed).
    pub fn focus(&self) {
        if self.closing.is_none() {
            ec_win::apps::force_foreground(self.hwnd.0 as isize);
        }
    }

    pub fn close(&mut self) {
        if self.closing.is_none() {
            self.closing = Some(Instant::now());
            self.dirty = true;
        }
    }

    /// 0..=1 opening progress (eased, may overshoot), None when fully closed.
    fn progress(&self) -> Option<f32> {
        let open = (self.opened.elapsed().as_secs_f32() / OPEN_SECS).min(1.0);
        let opened = ease_out_back(open);
        match self.closing {
            None => Some(opened),
            Some(t) => {
                let c = t.elapsed().as_secs_f32() / CLOSE_SECS;
                if c >= 1.0 {
                    None
                } else {
                    let k = 1.0 - c;
                    Some(opened.min(1.0) * k * k * (3.0 - 2.0 * k).max(0.0))
                }
            }
        }
    }

    pub fn animating(&self) -> bool {
        self.closing.is_some() || self.opened.elapsed().as_secs_f32() < OPEN_SECS
    }

    /// Moves/resizes the window for progress `p` and scales the visual.
    fn place(&mut self, p: f32) {
        let r = [
            lerp(self.from[0], self.to[0], p),
            lerp(self.from[1], self.to[1], p),
            lerp(self.from[2], self.to[2], p),
            lerp(self.from[3], self.to[3], p),
        ];
        let (w, h) = ((r[2] - r[0]).max(2.0), (r[3] - r[1]).max(2.0));
        let (fw, fh) = (self.to[2] - self.to[0], self.to[3] - self.to[1]);
        let (sx, sy) = (w / fw, h / fh);
        // Corner radius follows the panel; small while it is still an icon.
        // Rounded like an app icon while small, the panel radius once grown.
        let radius = (w.min(h) * 0.24).min(RADIUS * self.s);
        // SAFETY: our own window, visual and device.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                r[0].round() as i32,
                r[1].round() as i32,
                w.round() as i32,
                h.round() as i32,
                SWP_NOACTIVATE,
            );
            let rgn = CreateRoundRectRgn(
                0,
                0,
                w.round() as i32 + 1,
                h.round() as i32 + 1,
                (radius * 2.0) as i32,
                (radius * 2.0) as i32,
            );
            SetWindowRgn(self.hwnd, Some(rgn), true);
            let m = Matrix3x2 {
                M11: sx,
                M12: 0.0,
                M21: 0.0,
                M22: sy,
                M31: 0.0,
                M32: 0.0,
            };
            let _ = self.gfx.visual.SetTransform2(&m);
            let _ = self.gfx.dcomp.Commit();
        }
    }

    // ---- layout (final-size window pixels) ----

    fn search_rect(&self) -> D2D_RECT_F {
        let s = self.s;
        rect(PAD * s, PAD * s, (W - PAD) * s, (PAD + SEARCH_H) * s)
    }

    fn grid_rect(&self) -> D2D_RECT_F {
        let s = self.s;
        rect(
            (PAD - 8.0) * s,
            (PAD + SEARCH_H + 44.0) * s,
            (W - PAD + 8.0) * s,
            (H - BAR_H - 4.0) * s,
        )
    }

    fn cell(&self, n: usize) -> D2D_RECT_F {
        let g = self.grid_rect();
        let cw = (g.right - g.left) / COLS as f32;
        let ch = CELL_H * self.s;
        let (row, col) = ((n / COLS) as f32, (n % COLS) as f32);
        let top = g.top + row * ch - self.scroll;
        rect(g.left + col * cw, top, g.left + (col + 1.0) * cw, top + ch)
    }

    fn max_scroll(&self) -> f32 {
        let g = self.grid_rect();
        let rows = self.results.len().div_ceil(COLS) as f32;
        (rows * CELL_H * self.s - (g.bottom - g.top) + 8.0 * self.s).max(0.0)
    }

    fn bar_buttons(&self) -> [(Hit, D2D_RECT_F); 2] {
        let s = self.s;
        let cy = (H - BAR_H / 2.0) * s;
        let r = 20.0 * s;
        let power_x = (W - PAD - 20.0) * s;
        let settings_x = power_x - 52.0 * s;
        [
            (
                Hit::Settings,
                rect(settings_x - r, cy - r, settings_x + r, cy + r),
            ),
            (Hit::Power, rect(power_x - r, cy - r, power_x + r, cy + r)),
        ]
    }

    /// The logo and "Eclipse" in the bottom bar: opens the app window.
    fn eclipse_rect(&self) -> D2D_RECT_F {
        let s = self.s;
        let cy = (H - BAR_H / 2.0) * s;
        rect(
            PAD * s - 6.0 * s,
            cy - 18.0 * s,
            PAD * s + 130.0 * s,
            cy + 18.0 * s,
        )
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if inside(&self.eclipse_rect(), x, y) {
            return Some(Hit::Eclipse);
        }
        for (h, r) in self.bar_buttons() {
            if inside(&r, x, y) {
                return Some(h);
            }
        }
        let g = self.grid_rect();
        if !inside(&g, x, y) {
            return None;
        }
        (0..self.results.len())
            .find(|&n| inside(&self.cell(n), x, y))
            .map(Hit::App)
    }

    fn ensure_visible(&mut self, n: usize) {
        let g = self.grid_rect();
        let c = self.cell(n);
        if c.top < g.top {
            self.scroll -= g.top - c.top;
        } else if c.bottom > g.bottom {
            self.scroll += c.bottom - g.bottom;
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    /// Window client coordinates → final-size coordinates.
    fn to_local(&self, x: i32, y: i32) -> (f32, f32) {
        let p = self.progress().unwrap_or(1.0).max(0.01);
        let w = lerp(self.from[2] - self.from[0], self.to[2] - self.to[0], p);
        let h = lerp(self.from[3] - self.from[1], self.to[3] - self.to[1], p);
        let (fw, fh) = (self.to[2] - self.to[0], self.to[3] - self.to[1]);
        (x as f32 * fw / w.max(1.0), y as f32 * fh / h.max(1.0))
    }

    pub fn handle(&mut self, input: LauncherInput, catalog: &Catalog) -> Action {
        if self.closing.is_some() {
            return Action::None;
        }
        self.dirty = true;
        match input {
            LauncherInput::Deactivate => return Action::Close,
            LauncherInput::Leave => {
                self.pointer = None;
                self.hover = None;
            }
            LauncherInput::Move(x, y) => {
                let (x, y) = self.to_local(x, y);
                self.pointer = Some((x, y));
                self.hover = self.hit(x, y);
            }
            LauncherInput::Wheel(delta) => {
                self.scroll = (self.scroll - delta as f32 / 120.0 * CELL_H * self.s * 0.75)
                    .clamp(0.0, self.max_scroll());
                if let Some((x, y)) = self.pointer {
                    self.hover = self.hit(x, y);
                }
            }
            LauncherInput::Click(x, y) => {
                let (x, y) = self.to_local(x, y);
                return match self.hit(x, y) {
                    Some(Hit::App(n)) => self.launch(n, catalog),
                    Some(Hit::Settings) => Action::Launch("ms-settings:".into()),
                    Some(Hit::Eclipse) => Action::OpenApp,
                    Some(Hit::Power) => self.power_menu(),
                    None => Action::None,
                };
            }
            LauncherInput::Char(c) => match c {
                0x1B => return Action::Close,
                0x0D => return self.launch(self.selected, catalog),
                0x08 => {
                    self.query.pop();
                    self.refilter(catalog);
                }
                c if c >= 0x20 && c != 0x7F => {
                    if let Some(ch) = char::from_u32(c as u32) {
                        if self.query.chars().count() < 64 {
                            self.query.push(ch);
                            self.refilter(catalog);
                        }
                    }
                }
                _ => {}
            },
            LauncherInput::Key(vk) => {
                let n = self.results.len();
                if n > 0 {
                    let sel = self.selected as isize;
                    let next = match vk {
                        v if v == VK_RIGHT.0 as u32 => sel + 1,
                        v if v == VK_LEFT.0 as u32 => sel - 1,
                        v if v == VK_DOWN.0 as u32 => sel + COLS as isize,
                        v if v == VK_UP.0 as u32 => sel - COLS as isize,
                        _ => sel,
                    };
                    self.selected = next.clamp(0, n as isize - 1) as usize;
                    self.ensure_visible(self.selected);
                }
            }
        }
        Action::None
    }

    fn refilter(&mut self, catalog: &Catalog) {
        self.results = catalog.search(&self.query);
        self.selected = 0;
        self.scroll = 0.0;
        self.hover = None;
    }

    /// The catalog changed (apps or icons arrived).
    pub fn catalog_changed(&mut self, catalog: &Catalog) {
        self.results = catalog.search(&self.query);
        self.selected = self.selected.min(self.results.len().saturating_sub(1));
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
        self.dirty = true;
    }

    fn launch(&self, n: usize, catalog: &Catalog) -> Action {
        match self.results.get(n).and_then(|&i| catalog.apps.get(i)) {
            Some(app) => Action::Launch(app.path.clone()),
            None => Action::None,
        }
    }

    fn power_menu(&self) -> Action {
        const SHUTDOWN: u32 = 1;
        const RESTART: u32 = 2;
        const SIGNOUT: u32 = 3;
        let [_, r] = self.bar_buttons();
        let mut pt = POINT {
            x: (r.1.right * 1.0) as i32,
            y: r.1.top as i32,
        };
        // SAFETY: menu lives for this call only; our own window.
        let cmd = unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
            let Ok(menu) = CreatePopupMenu() else {
                return Action::None;
            };
            for (id, text) in [
                (SIGNOUT, &self.labels.sign_out),
                (RESTART, &self.labels.restart),
                (SHUTDOWN, &self.labels.shut_down),
            ] {
                let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
                let _ = AppendMenuW(menu, MF_STRING, id as usize, PCWSTR(wide.as_ptr()));
            }
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                None,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            cmd.0 as u32
        };
        match cmd {
            SHUTDOWN => Action::Run("shutdown.exe", "/s /t 0"),
            RESTART => Action::Run("shutdown.exe", "/r /t 0"),
            SIGNOUT => Action::Run("shutdown.exe", "/l"),
            _ => Action::None,
        }
    }

    /// Advances the animation and redraws when needed; false once closed.
    pub fn frame(&mut self, catalog: &Catalog) -> bool {
        let Some(p) = self.progress() else {
            return false;
        };
        let animating = self.animating();
        if animating {
            self.place(p);
        } else if !self.settled && self.closing.is_none() {
            self.settled = true;
            self.place(1.0);
            self.dirty = true;
        }
        let phase = self.opened.elapsed().as_millis() / 530;
        let blink = self.closing.is_none() && !animating && phase != self.blink_phase;
        self.blink_phase = phase;
        if self.dirty || animating || blink {
            self.dirty = false;
            if let Err(e) = self.draw(catalog, p) {
                log::warn!("launcher: draw failed: {e}");
            }
        }
        true
    }

    fn bitmap(&mut self, path: &str, catalog: &Catalog) -> Option<ID2D1Bitmap1> {
        if let Some(b) = self.icons.get(path) {
            return b.clone();
        }
        let pixels = catalog.icons.get(path)?.clone();
        let bitmap = pixels.and_then(|p| {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                ..Default::default()
            };
            // SAFETY: the pixel buffer outlives the call.
            unsafe {
                self.gfx
                    .ctx
                    .CreateBitmap(
                        D2D_SIZE_U {
                            width: p.width,
                            height: p.height,
                        },
                        Some(p.bgra.as_ptr() as *const _),
                        p.width * 4,
                        &props,
                    )
                    .ok()
            }
        });
        self.icons.insert(path.to_string(), bitmap.clone());
        bitmap
    }

    fn glass(&self, r: D2D_RECT_F, radius: f32, tint: f32, rim: f32, fade: f32) -> Result<()> {
        self.gfx.glass(r, radius, self.s, tint, rim, fade)
    }

    fn draw_logo(&self, cx: f32, cy: f32, size: f32, fade: f32) -> Result<()> {
        self.gfx.logo(cx, cy, size, fade)
    }

    fn draw(&mut self, catalog: &Catalog, p: f32) -> Result<()> {
        let s = self.s;
        let fade = ((p - 0.25) / 0.6).clamp(0.0, 1.0);
        let (fw, fh) = (W * s, H * s);
        let white = |a: f32| color(0xF4F5F8, a * fade);

        // Icon bitmaps for visible cells (created before drawing starts).
        let g_rect = self.grid_rect();
        let visible: Vec<(usize, D2D_RECT_F, String, String)> = (0..self.results.len())
            .filter_map(|n| {
                let c = self.cell(n);
                if c.bottom < g_rect.top || c.top > g_rect.bottom {
                    return None;
                }
                let app = catalog.apps.get(self.results[n])?;
                Some((n, c, app.path.clone(), app.name.clone()))
            })
            .collect();
        let bitmaps: Vec<Option<ID2D1Bitmap1>> = visible
            .iter()
            .map(|(_, _, path, _)| self.bitmap(path, catalog))
            .collect();

        let g = &self.gfx;
        // SAFETY: all resources belong to this context and thread.
        unsafe {
            g.ctx.SetTarget(&g.target);
            g.ctx.BeginDraw();
            g.ctx.Clear(Some(&D2D1_COLOR_F::default()));

            // Panel: dark tint over the acrylic, then the liquid-glass layers.
            let panel = rect(0.0, 0.0, fw, fh);
            let radius = RADIUS * s;
            let tint = g.linear(
                (0.0, 0.0),
                (0.0, fh),
                &[(0.0, color(0x1C2542, 0.50)), (1.0, color(NAVY, 0.66))],
            )?;
            g.ctx.FillRoundedRectangle(&rounded(panel, radius), &tint);
            let sheen = g.radial(
                (fw * 0.18, 0.0),
                (fw * 0.75, fh * 0.45),
                &[(0.0, color(0xFFFFFF, 0.10)), (1.0, color(0xFFFFFF, 0.0))],
            )?;
            g.ctx.FillRoundedRectangle(&rounded(panel, radius), &sheen);
            let glow = g.radial(
                (fw * 0.85, fh),
                (fw * 0.55, fh * 0.35),
                &[(0.0, color(CORONA, 0.10)), (1.0, color(CORONA, 0.0))],
            )?;
            g.ctx.FillRoundedRectangle(&rounded(panel, radius), &glow);
            self.glass(panel, radius, 0.6, 1.0, 1.0)?;

            // Search field.
            let sr = self.search_rect();
            self.glass(sr, SEARCH_H * s / 2.0, 1.2, 0.8, fade)?;
            let glyph_r = rect(sr.left + 6.0 * s, sr.top, sr.left + 46.0 * s, sr.bottom);
            g.text(
                "\u{E721}",
                &self.fonts.glyph,
                glyph_r,
                &g.solid(white(0.75))?,
            );
            let text_r = rect(sr.left + 46.0 * s, sr.top, sr.right - 16.0 * s, sr.bottom);
            let caret_x = if self.query.is_empty() {
                g.text(
                    &self.labels.search,
                    &self.fonts.search,
                    text_r,
                    &g.solid(white(0.45))?,
                );
                text_r.left
            } else {
                text_r.left
                    + g.text(
                        &self.query,
                        &self.fonts.search,
                        text_r,
                        &g.solid(white(0.95))?,
                    )
            };
            let blink_on = (self.opened.elapsed().as_millis() / 530) % 2 == 0;
            if blink_on && self.closing.is_none() {
                let cy = (sr.top + sr.bottom) / 2.0;
                g.ctx.FillRectangle(
                    &rect(
                        caret_x + 1.0,
                        cy - 10.0 * s,
                        caret_x + 1.0 + 1.6 * s,
                        cy + 10.0 * s,
                    ),
                    &g.solid(color(CORONA, 0.95 * fade))?,
                );
            }

            // Section title.
            let title = if self.query.trim().is_empty() {
                self.labels.all_apps.clone()
            } else {
                format!("{} · {}", self.labels.all_apps, self.results.len())
            };
            let tr = rect(
                PAD * s + 4.0 * s,
                (PAD + SEARCH_H + 14.0) * s,
                fw - PAD * s,
                (PAD + SEARCH_H + 38.0) * s,
            );
            g.text(&title, &self.fonts.title, tr, &g.solid(white(0.62))?);

            // Grid.
            g.ctx
                .PushAxisAlignedClip(&g_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let hover_n = match self.hover {
                Some(Hit::App(n)) => Some(n),
                _ => None,
            };
            for ((n, c, _, name), bitmap) in visible.iter().zip(&bitmaps) {
                let highlight =
                    hover_n == Some(*n) || (*n == self.selected && !self.query.is_empty());
                let pill = rect(
                    c.left + 5.0 * s,
                    c.top + 3.0 * s,
                    c.right - 5.0 * s,
                    c.bottom - 3.0 * s,
                );
                if highlight {
                    self.glass(pill, 18.0 * s, 1.6, 0.9, fade)?;
                }
                let icon = ICON * s;
                let ix = (c.left + c.right) / 2.0 - icon / 2.0;
                let iy = c.top + 12.0 * s;
                let ir = rect(ix, iy, ix + icon, iy + icon);
                match bitmap {
                    Some(b) => g.ctx.DrawBitmap(
                        b,
                        Some(&ir),
                        fade,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    ),
                    None => g.ctx.FillRoundedRectangle(
                        &rounded(ir, icon * 0.24),
                        &g.solid(color(0x3F4560, 0.6 * fade))?,
                    ),
                }
                let nr = rect(
                    c.left + 8.0 * s,
                    iy + icon + 8.0 * s,
                    c.right - 8.0 * s,
                    c.bottom - 4.0 * s,
                );
                g.text(name, &self.fonts.name, nr, &g.solid(white(0.90))?);
            }
            if self.results.is_empty() {
                let text = if catalog.apps.is_empty() && catalog.loading() {
                    "…"
                } else {
                    &self.labels.nothing_found
                };
                g.text(text, &self.fonts.empty, g_rect, &g.solid(white(0.55))?);
            }
            g.ctx.PopAxisAlignedClip();

            // Scroll indicator.
            let max = self.max_scroll();
            if max > 0.0 {
                let track = g_rect.bottom - g_rect.top;
                let total = track + max;
                let len = (track * track / total).max(28.0 * s);
                let top = g_rect.top + (track - len) * (self.scroll / max);
                let x = fw - 10.0 * s;
                g.ctx.FillRoundedRectangle(
                    &rounded(rect(x - 1.5 * s, top, x + 1.5 * s, top + len), 1.5 * s),
                    &g.solid(white(0.30))?,
                );
            }

            // Bottom bar: divider, logo, settings and power.
            let line_y = (H - BAR_H) * s;
            g.ctx.FillRectangle(
                &rect(PAD * s, line_y, fw - PAD * s, line_y + 1.0),
                &g.solid(white(0.10))?,
            );
            let cy = (H - BAR_H / 2.0) * s;
            if self.hover == Some(Hit::Eclipse) {
                let r = self.eclipse_rect();
                self.glass(r, (r.bottom - r.top) / 2.0, 1.8, 1.0, fade)?;
            }
            self.draw_logo(PAD * s + 14.0 * s, cy, 28.0 * s, fade)?;
            g.text(
                "Eclipse",
                &self.fonts.title,
                rect(PAD * s + 36.0 * s, cy - 12.0 * s, fw / 2.0, cy + 12.0 * s),
                &g.solid(white(0.85))?,
            );
            for (hit, r) in self.bar_buttons() {
                if self.hover == Some(hit) {
                    self.glass(r, (r.right - r.left) / 2.0, 1.8, 1.0, fade)?;
                }
                let glyph = if hit == Hit::Power {
                    "\u{E7E8}"
                } else {
                    "\u{E713}"
                };
                g.text(glyph, &self.fonts.glyph, r, &g.solid(white(0.9))?);
            }

            let end = g.ctx.EndDraw(None, None);
            g.ctx.SetTarget(None);
            end?;
            g.swapchain.Present(1, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        // SAFETY: our own window.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

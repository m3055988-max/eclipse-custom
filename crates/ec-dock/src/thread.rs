//! The dock thread: state, scanning, input, animation and drawing.

use crate::preview::Preview;
use crate::render::{Frame, IconDraw, Renderer};
use crate::window::{self, primary_monitor, DockWindow, Input, WM_APPBAR};
use crate::{DockConfig, DockEvent, EventSink};
use ec_core::dock::{
    self, bounce, drop_index, ease, hit, over_dock, place, slots, target_scales, DockItem,
    DockMonitor, DockPosition, Metrics, Placement, RunningApp, Slot, SlotKind, SlotNames,
    BOUNCE_SECONDS,
};
use ec_win::apps::{self, Edge};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetCursorPos, GetForegroundWindow, MsgWaitForMultipleObjects,
    PeekMessageW, TranslateMessage, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, GA_ROOTOWNER, MSG, PM_REMOVE, QS_ALLINPUT, WINEVENT_OUTOFCONTEXT,
};

const SCAN_EVERY: Duration = Duration::from_millis(1000);
const FRAME: Duration = Duration::from_millis(16);

thread_local! {
    static RESCAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Explorer shows a taskbar again (Win key, settings change…): hide it at once.
unsafe extern "system" fn on_taskbar_show(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    id_object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // OBJID_WINDOW = 0: the window itself.
    if id_object == 0 && apps::is_taskbar(hwnd.0 as isize) {
        apps::set_taskbars_visible(false);
    }
}

/// Keeps the system taskbar hidden while the dock is on screen.
struct TaskbarHider {
    pid: u32,
    hook: Option<HWINEVENTHOOK>,
}

impl TaskbarHider {
    fn start() -> Self {
        let mut h = Self { pid: 0, hook: None };
        h.check();
        h
    }

    /// Hides the taskbars and (re)hooks Explorer if it restarted.
    fn check(&mut self) {
        let pid = apps::taskbar_process();
        if pid != self.pid {
            self.unhook();
            self.pid = pid;
            if pid != 0 {
                // SAFETY: out-of-context hook on Explorer, delivered to this thread.
                let h = unsafe {
                    SetWinEventHook(
                        EVENT_OBJECT_SHOW,
                        EVENT_OBJECT_SHOW,
                        None,
                        Some(on_taskbar_show),
                        pid,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    )
                };
                self.hook = (!h.is_invalid()).then_some(h);
            }
        }
        if apps::set_taskbars_visible(false) {
            log::info!("dock: system taskbar hidden");
        }
    }

    fn unhook(&mut self) {
        if let Some(h) = self.hook.take() {
            // SAFETY: our own hook.
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
    }
}

impl Drop for TaskbarHider {
    fn drop(&mut self) {
        self.unhook();
        if apps::set_taskbars_visible(true) {
            log::info!("dock: system taskbar shown");
        }
    }
}

unsafe extern "system" fn on_win_event(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    RESCAN.with(|r| r.set(true));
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

fn wait(timeout: Duration) {
    // SAFETY: waits for input messages or the timeout.
    unsafe {
        MsgWaitForMultipleObjects(None, false, timeout.as_millis() as u32, QS_ALLINPUT);
    }
}

fn edge(p: DockPosition) -> Edge {
    match p {
        DockPosition::Bottom => Edge::Bottom,
        DockPosition::Left => Edge::Left,
        DockPosition::Right => Edge::Right,
    }
}

/// Window on screen plus everything drawn into it.
struct Shown {
    window: DockWindow,
    renderer: Option<Renderer>,
    rect: [i32; 4],
    monitor: [i32; 4],
    scale: f32,
    appbar: bool,
    hook: Option<HWINEVENTHOOK>,
    /// Lone Win key → launcher (only while the dock is on screen); held
    /// for its lifetime, dropping it removes the hook.
    _win_key: Option<ec_win::keys::WinKeyHook>,
}

impl Shown {
    fn size(&self) -> (f32, f32) {
        (
            (self.rect[2] - self.rect[0]) as f32,
            (self.rect[3] - self.rect[1]) as f32,
        )
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if self.appbar {
            apps::appbar_remove(self.window.raw());
        }
        if let Some(h) = self.hook.take() {
            // SAFETY: our own hook.
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
    }
}

struct State {
    config: Option<DockConfig>,
    shown: Option<Shown>,
    hider: Option<TaskbarHider>,
    catalog: crate::catalog::Catalog,
    launcher: Option<crate::launcher::Launcher>,
    /// When the launcher last closed (a click on Start that closed it by
    /// deactivation must not reopen it).
    launcher_closed: Option<Instant>,
    /// The Start icon on screen, from the last draw.
    start_screen: Option<[f32; 4]>,
    /// Last lone Win press: on some Windows builds the system Start still
    /// opens, so it is closed again for a short while after the press.
    win_pressed: Option<Instant>,
    /// Known monitors (primary first) and the one the dock is on.
    monitors: Vec<([i32; 4], f32)>,
    monitor: usize,
    /// Cursor resting on another monitor's dock edge: which and since when.
    edge: Option<(usize, Instant)>,
    fullscreen: bool,
    names: HashMap<String, String>,
    running: Vec<RunningApp>,
    slots: Vec<Slot>,
    front: Option<isize>,
    scales: Vec<f32>,
    pointer: Option<(f32, f32)>,
    bounces: HashMap<String, (Instant, usize)>,
    last_scan: Option<Instant>,
    dirty: bool,
    events: EventSink,
    import_sent: bool,
    drag: Option<Drag>,
    preview: Option<Preview>,
    /// Slot under the pointer and since when (for opening previews).
    hover: Option<(usize, Instant)>,
    in_preview: bool,
    /// When the pointer left both the dock and the preview.
    left_at: Option<Instant>,
    clock: (String, String),
}

struct Drag {
    from: usize,
    start: f32,
    active: bool,
}

const PREVIEW_DELAY: Duration = Duration::from_millis(450);
const PREVIEW_LINGER: Duration = Duration::from_millis(350);

fn clock_text() -> (String, String) {
    // SAFETY: plain struct.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (
        format!("{:02}:{:02}", t.wHour, t.wMinute),
        format!("{:02}.{:02}", t.wDay, t.wMonth),
    )
}

pub fn run(rx: Receiver<DockConfig>, thread_id: Arc<AtomicU32>, events: EventSink) {
    // SAFETY: COM for this thread (shell icons, shortcuts).
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // SAFETY: plain query.
    thread_id.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
    let mut s = State {
        config: None,
        shown: None,
        hider: None,
        catalog: Default::default(),
        launcher: None,
        launcher_closed: None,
        start_screen: None,
        win_pressed: None,
        monitors: window::monitors(),
        monitor: 0,
        edge: None,
        fullscreen: false,
        names: HashMap::new(),
        running: Vec::new(),
        slots: Vec::new(),
        front: None,
        scales: Vec::new(),
        pointer: None,
        bounces: HashMap::new(),
        last_scan: None,
        dirty: true,
        events,
        import_sent: false,
        drag: None,
        preview: None,
        hover: None,
        in_preview: false,
        left_at: None,
        clock: clock_text(),
    };

    loop {
        // Drain config updates.
        loop {
            match rx.try_recv() {
                Ok(c) => {
                    if let Some(o) = s.config.as_ref() {
                        let (a, b) = (&o.settings, &c.settings);
                        if (a.launcher, a.win_key) != (b.launcher, b.win_key) {
                            s.launcher = None;
                            s.shown = None; // recreated with or without the Win key hook
                        }
                    }
                    if s.config.as_ref().map(|o| &o.settings) != Some(&c.settings) {
                        s.dirty = true;
                        if let Some(sh) = s.shown.as_mut() {
                            sh.renderer = None; // sizes may have changed
                        }
                        s.last_scan = None;
                    }
                    s.config = Some(c);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    s.shown = None;
                    s.hider = None;
                    return;
                }
            }
        }

        let hide = s.config.as_ref().is_some_and(|c| c.hide_taskbar);
        if hide && s.hider.is_none() {
            s.hider = Some(TaskbarHider::start());
        } else if !hide {
            s.hider = None;
        }

        let visible = s.config.as_ref().is_some_and(|c| c.visible);
        if !visible {
            s.launcher = None;
            s.shown = None;
            s.pointer = None;
            pump();
            if let Some(h) = s.hider.as_mut() {
                // Dock steps aside (fullscreen app) but stays on: keep the
                // taskbar hidden, which needs the hook events pumped.
                h.check();
                wait(SCAN_EVERY);
                continue;
            }
            match rx.recv() {
                Ok(c) => {
                    s.config = Some(c);
                    s.dirty = true;
                    s.last_scan = None;
                }
                Err(_) => return,
            }
            continue;
        }

        if s.shown.is_none() {
            if let Err(e) = s.create() {
                log::warn!("dock: could not create the window: {e}");
                s.shown = None;
                wait(Duration::from_secs(5));
                continue;
            }
        }

        if !s.import_sent && !s.cfg().settings.pins_imported {
            s.import_sent = true;
            let pins = apps::taskbar_pins()
                .into_iter()
                .map(|p| DockItem {
                    name: apps::display_name(&p),
                    target: apps::shortcut_target(&p).unwrap_or_default(),
                    path: p,
                })
                .collect();
            (s.events)(DockEvent::ImportPins(pins));
        }

        pump();
        for input in window::take_input() {
            s.handle(input);
        }
        if crate::LAUNCH.swap(false, Ordering::AcqRel) {
            s.win_pressed = Some(Instant::now());
            s.toggle_launcher();
        }
        let guarding = s
            .win_pressed
            .is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
        if guarding && apps::system_start_in_front() {
            apps::dismiss_system_start();
            log::info!("launcher: closed the system Start menu");
            if let Some(l) = s.launcher.as_ref() {
                l.focus();
            }
        }
        if s.catalog.poll() {
            if let Some(l) = s.launcher.as_mut() {
                l.catalog_changed(&s.catalog);
            }
        }
        let mut launcher_busy = false;
        if let Some(l) = s.launcher.as_mut() {
            if l.frame(&s.catalog) {
                launcher_busy = l.animating();
            } else {
                s.launcher = None;
                s.launcher_closed = Some(Instant::now());
            }
        }
        if RESCAN.with(|r| r.replace(false)) {
            s.last_scan = None;
        }
        let now = Instant::now();
        if s.last_scan
            .is_none_or(|t| now.duration_since(t) >= SCAN_EVERY)
        {
            s.last_scan = Some(now);
            s.scan();
        }

        if s.last_scan.is_none() {
            // Monitors may have changed without a display message reaching us.
            s.monitors = window::monitors();
        }
        let watching_edges = s.follow_cursor();
        let animating = s.step();
        if s.dirty || animating {
            s.dirty = false;
            if let Err(e) = s.draw() {
                log::warn!("dock: draw failed: {e}");
                if let Some(sh) = s.shown.as_mut() {
                    sh.renderer = None;
                }
                s.dirty = true;
                wait(Duration::from_millis(500));
            }
        }

        if animating || launcher_busy || guarding {
            wait(FRAME);
        } else if s.launcher.is_some() || watching_edges || s.preview.is_some() {
            // Caret blink and icons arriving from the catalog worker.
            wait(Duration::from_millis(100));
        } else {
            let next = s
                .last_scan
                .map_or(Duration::ZERO, |t| SCAN_EVERY.saturating_sub(t.elapsed()));
            wait(next.max(Duration::from_millis(10)));
        }
    }
}

impl State {
    fn cfg(&self) -> &DockConfig {
        self.config.as_ref().expect("config while shown")
    }

    fn metrics(&self, scale: f32) -> Metrics {
        Metrics::new(&self.cfg().settings, scale)
    }

    fn layout_rects(&self) -> ([i32; 4], [i32; 4], f32, bool) {
        let (monitor, scale) = self.current_monitor();
        let m = self.metrics(scale);
        let pos = self.cfg().settings.position;
        let thickness = m.window_thickness() as i32;
        (
            dock::window_rect(monitor, pos, thickness),
            monitor,
            scale,
            self.cfg().settings.reserve_space,
        )
    }

    fn create(&mut self) -> windows::core::Result<()> {
        let (rect, monitor, scale, reserve) = self.layout_rects();
        let window = DockWindow::new(rect)?;
        let mut appbar = false;
        let mut rect = rect;
        if reserve && apps::appbar_register(window.raw(), WM_APPBAR) {
            appbar = true;
            rect = self.reserve(&window, monitor, scale);
        }
        // SAFETY: out-of-context hook delivered to this thread's queue.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_MINIMIZEEND,
                None,
                Some(on_win_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        window.place(rect);
        let settings = &self.cfg().settings;
        let win_key = (settings.launcher && settings.win_key).then(|| {
            // SAFETY: plain query.
            let me = unsafe { GetCurrentThreadId() };
            ec_win::keys::WinKeyHook::spawn(move || {
                crate::LAUNCH.store(true, Ordering::Release);
                // SAFETY: wakes the dock thread; harmless if it is gone.
                unsafe {
                    let _ = PostThreadMessageW(me, crate::WM_WAKE, WPARAM(0), LPARAM(0));
                }
            })
        });
        if settings.launcher {
            self.catalog.refresh();
        }
        self.shown = Some(Shown {
            window,
            renderer: None,
            rect,
            monitor,
            scale,
            appbar,
            hook: (!hook.is_invalid()).then_some(hook),
            _win_key: win_key,
        });
        self.dirty = true;
        self.update_visibility();
        Ok(())
    }

    /// Reserves the edge and returns the window rect next to the granted area.
    fn reserve(&self, window: &DockWindow, monitor: [i32; 4], scale: f32) -> [i32; 4] {
        let m = self.metrics(scale);
        let pos = self.cfg().settings.position;
        let granted = apps::appbar_set_pos(window.raw(), edge(pos), monitor, m.reserved() as i32);
        let t = m.window_thickness() as i32;
        let [l, top, r, b] = monitor;
        match pos {
            DockPosition::Bottom => [l, granted[3] - t, r, granted[3]],
            DockPosition::Left => [granted[0], top, granted[0] + t, b],
            DockPosition::Right => [granted[2] - t, top, granted[2], b],
        }
    }

    fn relayout(&mut self) {
        let (rect, monitor, scale, _) = self.layout_rects();
        let Some(sh) = self.shown.as_ref() else {
            return;
        };
        let rect = if sh.appbar {
            self.reserve(&sh.window, monitor, scale)
        } else {
            rect
        };
        let sh = self.shown.as_mut().expect("shown");
        if rect != sh.rect || (scale - sh.scale).abs() > 0.001 {
            sh.window.place(rect);
            sh.rect = rect;
            sh.monitor = monitor;
            sh.scale = scale;
            sh.renderer = None;
        }
        self.dirty = true;
    }

    fn update_visibility(&self) {
        if let Some(sh) = &self.shown {
            sh.window.show(!self.fullscreen);
        }
    }

    fn scan(&mut self) {
        if let Some(sh) = self.shown.as_mut() {
            // Other topmost windows may have covered the dock.
            sh.window.raise();
        }
        if let Some(h) = self.hider.as_mut() {
            h.check();
        }
        let running = apps::running_apps(&mut self.names);
        // SAFETY: plain query.
        let front = unsafe {
            let f = GetForegroundWindow();
            let root = GetAncestor(f, GA_ROOTOWNER);
            if root.is_invalid() {
                f
            } else {
                root
            }
        };
        let front = Some(front.0 as isize);
        let l = &self.cfg().labels;
        let names = SlotNames {
            start: l.start.clone(),
            downloads: l.downloads.clone(),
            recycle_bin: l.recycle_bin.clone(),
        };
        let clock = clock_text();
        if clock != self.clock {
            self.clock = clock;
            self.dirty = true;
        }
        if self.drag.as_ref().is_some_and(|d| d.active) {
            // Keep the order being dragged until the drop.
            self.running = running;
            return;
        }
        let new_slots = slots(&self.cfg().settings, &running, &names);
        // A launched app showed a window: stop its bounce.
        self.bounces.retain(|key, (_, before)| {
            new_slots
                .iter()
                .find(|s| &s.key == key)
                .is_none_or(|s| s.windows.len() <= *before)
        });
        if new_slots != self.slots || front != self.front {
            self.slots = new_slots;
            self.front = front;
            self.dirty = true;
        }
        self.running = running;
    }

    /// Advances animations; true while something moves.
    fn step(&mut self) -> bool {
        let Some(sh) = self.shown.as_ref() else {
            return false;
        };
        let m = self.metrics(sh.scale);
        let (w, h) = sh.size();
        let length = self.along_length(w, h);
        let pointer = self.pointer.map(|(a, _)| a);
        let target = target_scales(&m, length, self.slots.len(), pointer);
        let moving = ease(&mut self.scales, &target, FRAME.as_secs_f32());
        self.bounces
            .retain(|_, (t, _)| t.elapsed().as_secs_f32() < BOUNCE_SECONDS);
        let waiting = self.previews();
        moving || !self.bounces.is_empty() || waiting
    }

    /// Opens or closes window previews; true while a timer is pending.
    fn previews(&mut self) -> bool {
        if !self.cfg().settings.previews || self.drag.as_ref().is_some_and(|d| d.active) {
            self.preview = None;
            return false;
        }
        self.check_pointer();
        let hovered = self
            .pointer
            .and_then(|(a, c)| self.placement().and_then(|(m, p, _, _)| hit(&m, &p, a, c)));
        match (hovered, self.hover) {
            (Some(i), Some((j, _))) if i == j => {}
            (Some(i), _) => self.hover = Some((i, Instant::now())),
            (None, _) => self.hover = None,
        }
        // Close when the pointer is neither on the dock nor on the preview.
        if self.pointer.is_none() && !self.in_preview {
            let since = *self.left_at.get_or_insert_with(Instant::now);
            if since.elapsed() >= PREVIEW_LINGER {
                self.preview = None;
                self.left_at = None;
                return false;
            }
            return self.preview.is_some();
        }
        self.left_at = None;
        let Some((i, since)) = self.hover else {
            return false;
        };
        let Some(slot) = self.slots.get(i).cloned() else {
            return false;
        };
        if self.preview.as_ref().is_some_and(|p| p.key == slot.key) {
            return false;
        }
        if slot.windows.is_empty() {
            if self.preview.is_some() && !self.in_preview {
                self.preview = None;
            }
            return false;
        }
        if since.elapsed() < PREVIEW_DELAY && self.preview.is_none() {
            return true;
        }
        self.open_preview(i, &slot);
        false
    }

    /// While a preview is open, checks the real cursor position instead of
    /// trusting mouse-leave messages alone: those are lost when a preview is
    /// replaced under the pointer, and the preview then stayed on screen.
    fn check_pointer(&mut self) {
        let Some(preview) = self.preview.as_ref() else {
            self.in_preview = false;
            return;
        };
        let mut pt = POINT::default();
        // SAFETY: fills a plain struct.
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }
        self.in_preview = preview.contains(pt.x, pt.y);
        let on_dock = match (self.shown.as_ref(), self.placement()) {
            (Some(sh), Some((m, p, w, h))) => {
                let (a, c) =
                    self.to_dock((pt.x - sh.rect[0]) as f32, (pt.y - sh.rect[1]) as f32, w, h);
                over_dock(&m, &p, a, c) || hit(&m, &p, a, c).is_some()
            }
            _ => false,
        };
        if !on_dock && self.pointer.is_some() {
            self.pointer = None;
            self.dirty = true;
        }
    }

    fn open_preview(&mut self, i: usize, slot: &Slot) {
        let Some((m, p, w, h)) = self.placement() else {
            return;
        };
        let Some(sh) = self.shown.as_ref() else {
            return;
        };
        let place = p.icons[i];
        let reach = m.margin + m.pad + m.icon * m.max_scale.max(1.0) + 8.0 * sh.scale;
        let (x, y) = self.to_window(place.center, reach, w, h);
        let anchor = (sh.rect[0] + x as i32, sh.rect[1] + y as i32);
        let scale = sh.scale;
        let windows: Vec<(isize, String)> = slot
            .windows
            .iter()
            .map(|&hwnd| (hwnd, apps::window_title(hwnd)))
            .collect();
        let pos = self.position();
        self.preview = None;
        self.preview = Preview::open(
            &slot.key,
            &windows,
            anchor,
            pos == DockPosition::Bottom,
            pos == DockPosition::Left,
            scale,
        );
    }

    fn position(&self) -> DockPosition {
        self.cfg().settings.position
    }

    fn along_length(&self, w: f32, h: f32) -> f32 {
        match self.position() {
            DockPosition::Bottom => w,
            _ => h,
        }
    }

    /// Window pixels → dock space (along, cross).
    fn to_dock(&self, x: f32, y: f32, w: f32, h: f32) -> (f32, f32) {
        match self.position() {
            DockPosition::Bottom => (x, h - y),
            DockPosition::Left => (y, x),
            DockPosition::Right => (y, w - x),
        }
    }

    /// Dock space → window pixels.
    fn to_window(&self, along: f32, cross: f32, w: f32, h: f32) -> (f32, f32) {
        match self.position() {
            DockPosition::Bottom => (along, h - cross),
            DockPosition::Left => (cross, along),
            DockPosition::Right => (w - cross, along),
        }
    }

    /// Rectangle in window pixels from dock-space extents.
    fn rect(&self, a0: f32, a1: f32, c0: f32, c1: f32, w: f32, h: f32) -> D2D_RECT_F {
        let (x0, y0) = self.to_window(a0, c0, w, h);
        let (x1, y1) = self.to_window(a1, c1, w, h);
        D2D_RECT_F {
            left: x0.min(x1),
            top: y0.min(y1),
            right: x0.max(x1),
            bottom: y0.max(y1),
        }
    }

    fn placement(&self) -> Option<(Metrics, Placement, f32, f32)> {
        let sh = self.shown.as_ref()?;
        let m = self.metrics(sh.scale);
        let (w, h) = sh.size();
        let scales = if self.scales.len() == self.slots.len() {
            self.scales.clone()
        } else {
            vec![1.0; self.slots.len()]
        };
        Some((m, place(&m, self.along_length(w, h), &scales), w, h))
    }

    fn draw(&mut self) -> windows::core::Result<()> {
        let Some((m, p, w, h)) = self.placement() else {
            return Ok(());
        };
        let scale = self.shown.as_ref().map_or(1.0, |s| s.scale);
        let hovered = self.pointer.and_then(|(a, c)| hit(&m, &p, a, c));

        // Icons (load missing ones at the largest size they can reach).
        let icon_px = (m.icon * m.max_scale.max(1.0)).ceil().min(256.0) as u32;
        {
            let sh = self.shown.as_mut().expect("shown");
            if sh.renderer.is_none() {
                sh.renderer = Some(Renderer::new(sh.window.hwnd, w as u32, h as u32, true)?);
            }
        }
        let missing: Vec<(String, String)> = {
            let r = self
                .shown
                .as_ref()
                .and_then(|s| s.renderer.as_ref())
                .expect("renderer");
            self.slots
                .iter()
                .filter(|s| {
                    !matches!(s.kind, SlotKind::Start | SlotKind::Clock) && !r.has_icon(&s.key)
                })
                .map(|s| (s.key.clone(), s.path.clone()))
                .collect()
        };
        for (key, path) in missing {
            let pixels = apps::icon(&path, icon_px);
            if let Some(r) = self.shown.as_mut().and_then(|s| s.renderer.as_mut()) {
                r.set_icon(&key, pixels);
            }
        }

        let base = m.margin + m.pad;
        let mut icons = Vec::new();
        let mut region_icons = Vec::new();
        for (slot, place) in self.slots.iter().zip(&p.icons) {
            let lift = self
                .bounces
                .get(&slot.key)
                .map_or(0.0, |(t, _)| bounce(t.elapsed().as_secs_f32()) * m.icon);
            let a0 = place.center - place.size / 2.0;
            let c0 = base + lift;
            let rect = self.rect(a0, a0 + place.size, c0, c0 + place.size, w, h);
            region_icons.push(rect);
            if slot.kind == SlotKind::Start {
                if let Some(sh) = self.shown.as_ref() {
                    let (ox, oy) = (sh.rect[0] as f32, sh.rect[1] as f32);
                    self.start_screen = Some([
                        rect.left + ox,
                        rect.top + oy,
                        rect.right + ox,
                        rect.bottom + oy,
                    ]);
                }
            }
            let running = !slot.windows.is_empty();
            let in_front = self.front.is_some_and(|f| slot.windows.contains(&f));
            let dot = self.to_window(place.center, m.margin + m.pad * 0.45, w, h);
            icons.push(IconDraw {
                key: &slot.key,
                rect,
                start: slot.kind == SlotKind::Start,
                clock: (slot.kind == SlotKind::Clock).then(|| self.clock.clone()),
                indicator: if in_front { 2 } else { u8::from(running) },
                dot,
            });
        }
        let plate = self.rect(
            p.plate_start,
            p.plate_end,
            m.margin,
            m.margin + m.plate_thickness(),
            w,
            h,
        );
        let radius = m.icon * 0.32;

        let label = hovered.and_then(|i| {
            let slot = self.slots.get(i)?;
            let place = p.icons.get(i)?;
            let gap = 14.0 * scale;
            let (a, c) = match self.position() {
                DockPosition::Bottom => (place.center, base + place.size + gap + 10.0 * scale),
                // Beside the icon, toward the screen center.
                _ => (place.center, base + place.size + gap + 60.0 * scale),
            };
            Some((slot.name.clone(), self.to_window(a, c, w, h)))
        });

        // Clickable region: plate, icons and the label.
        let to_rect = |r: &D2D_RECT_F| RECT {
            left: r.left.floor() as i32,
            top: r.top.floor() as i32,
            right: r.right.ceil() as i32,
            bottom: r.bottom.ceil() as i32,
        };
        let mut plain: Vec<RECT> = region_icons.iter().map(to_rect).collect();
        if let Some((_, (x, y))) = &label {
            // The text is measured while drawing; reserve a generous box.
            let (hw, hh) = (260.0 * scale, 20.0 * scale);
            plain.push(to_rect(&D2D_RECT_F {
                left: x - hw,
                top: y - hh,
                right: x + hw,
                bottom: y + hh,
            }));
        }
        if let Some(sh) = self.shown.as_ref() {
            sh.window
                .set_region(&[(to_rect(&plate), radius as i32)], &plain);
        }

        let frame = Frame {
            plate,
            radius,
            icons,
            label: label.as_ref().map(|(t, p)| (t.as_str(), *p)),
            scale,
        };
        let r = self
            .shown
            .as_mut()
            .and_then(|s| s.renderer.as_mut())
            .expect("renderer");
        r.draw(&frame)
    }

    fn slot_at(&self, x: i32, y: i32) -> Option<usize> {
        let (m, p, w, h) = self.placement()?;
        let (a, c) = self.to_dock(x as f32, y as f32, w, h);
        hit(&m, &p, a, c)
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Move(x, y) => {
                let Some(sh) = self.shown.as_ref() else {
                    return;
                };
                let (w, h) = sh.size();
                let (a, c) = self.to_dock(x as f32, y as f32, w, h);
                if self.drag_move(a) {
                    self.pointer = Some((a, c));
                    self.dirty = true;
                    return;
                }
                let inside = self.placement().is_some_and(|(m, p, _, _)| {
                    over_dock(&m, &p, a, c) || hit(&m, &p, a, c).is_some()
                });
                self.pointer = inside.then_some((a, c));
                self.dirty = true;
            }
            Input::Leave => {
                self.pointer = None;
                self.dirty = true;
            }
            Input::Down(x, y) => {
                self.drag = self.slot_at(x, y).and_then(|i| {
                    let pinned = self.slots.get(i)?.kind == SlotKind::Pinned;
                    let (_, _, w, h) = self.placement()?;
                    let (a, _) = self.to_dock(x as f32, y as f32, w, h);
                    pinned.then_some(Drag {
                        from: i,
                        start: a,
                        active: false,
                    })
                });
            }
            Input::Left(x, y) => {
                if let Some(drag) = self.drag.take().filter(|d| d.active) {
                    self.drop(drag, x, y);
                } else if let Some(i) = self.slot_at(x, y) {
                    self.click(i);
                }
            }
            Input::PreviewEnter => {
                self.in_preview = true;
            }
            Input::PreviewLeave => {
                self.in_preview = false;
                self.dirty = true;
            }
            Input::PreviewClick(x, y) => {
                if let Some(hwnd) = self.preview.as_ref().and_then(|p| p.hit(x, y)) {
                    apps::activate_or_minimize(hwnd);
                    self.preview = None;
                    self.in_preview = false;
                    self.last_scan = None;
                }
            }
            Input::Middle(x, y) => {
                if let Some(slot) = self.slot_at(x, y).and_then(|i| self.slots.get(i).cloned()) {
                    if slot.kind != SlotKind::Start {
                        self.launch(&slot);
                    }
                }
            }
            Input::Right(x, y) => {
                if let Some(i) = self.slot_at(x, y) {
                    self.context_menu(i);
                } else {
                    self.context_menu(usize::MAX);
                }
            }
            Input::Layout => {
                self.monitors = window::monitors();
                if let Some(r) = self.shown.as_mut().and_then(|s| s.renderer.as_mut()) {
                    r.clear_icons();
                }
                self.relayout();
            }
            Input::Launcher(i) => self.launcher_input(i),
            Input::Fullscreen(on) => {
                self.fullscreen = on;
                self.update_visibility();
            }
        }
    }

    /// Moves a dragged pinned icon; true while a drag is active.
    fn drag_move(&mut self, along: f32) -> bool {
        let Some(scale) = self.shown.as_ref().map(|s| s.scale) else {
            return false;
        };
        let Some(drag) = self.drag.as_mut() else {
            return false;
        };
        if !drag.active && (along - drag.start).abs() > 8.0 * scale {
            drag.active = true;
            self.preview = None;
        }
        let Some(drag) = self.drag.as_ref() else {
            return false;
        };
        if !drag.active {
            return false;
        }
        let from = drag.from;
        let Some((_, p, _, _)) = self.placement() else {
            return true;
        };
        let pinned: Vec<usize> = (0..self.slots.len())
            .filter(|&i| self.slots[i].kind == SlotKind::Pinned)
            .collect();
        if pinned.is_empty() {
            return true;
        }
        let centers: Vec<f32> = pinned.iter().map(|&i| p.icons[i].center).collect();
        let to = pinned[drop_index(&centers, along)];
        if to != from {
            let slot = self.slots.remove(from);
            self.slots.insert(to, slot);
            if let Some(d) = self.drag.as_mut() {
                d.from = to;
            }
        }
        true
    }

    fn drop(&mut self, drag: Drag, x: i32, y: i32) {
        let Some((m, _, w, h)) = self.placement() else {
            return;
        };
        let (_, cross) = self.to_dock(x as f32, y as f32, w, h);
        let sink = self.events.clone();
        if cross > m.window_thickness() + m.icon {
            // Dragged well away from the dock: unpin.
            if let Some(slot) = self.slots.get(drag.from) {
                sink(DockEvent::Unpin(slot.path.clone()));
            }
        } else {
            let order = self
                .slots
                .iter()
                .filter(|s| s.kind == SlotKind::Pinned)
                .map(|s| s.path.clone())
                .collect();
            sink(DockEvent::Reorder(order));
        }
        self.last_scan = None;
        self.dirty = true;
    }

    fn launch(&mut self, slot: &Slot) {
        if apps::launch(&slot.path) {
            if self.cfg().settings.bounce {
                self.bounces
                    .insert(slot.key.clone(), (Instant::now(), slot.windows.len()));
            }
        } else {
            log::warn!("dock: could not launch {}", slot.path);
        }
    }

    fn click(&mut self, i: usize) {
        let Some(slot) = self.slots.get(i).cloned() else {
            return;
        };
        match slot.kind {
            SlotKind::Start => {
                if self.cfg().settings.launcher {
                    self.toggle_launcher();
                } else {
                    apps::open_start_menu();
                }
            }
            SlotKind::Clock => {
                apps::launch("ms-actioncenter:");
            }
            SlotKind::Folder => {
                apps::launch(&slot.path);
            }
            _ if slot.windows.is_empty() => self.launch(&slot),
            _ => {
                // Several windows: bring the next one forward each click.
                let pos = self
                    .front
                    .and_then(|f| slot.windows.iter().position(|&w| w == f));
                let target = match pos {
                    Some(p) if slot.windows.len() > 1 => slot.windows[(p + 1) % slot.windows.len()],
                    _ => slot.windows[0],
                };
                apps::activate_or_minimize(target);
                self.last_scan = None;
            }
        }
    }

    fn current_monitor(&self) -> ([i32; 4], f32) {
        let index = match self.cfg().settings.monitor {
            DockMonitor::Primary => 0,
            DockMonitor::Follow => self.monitor,
        };
        self.monitors
            .get(index)
            .or(self.monitors.first())
            .copied()
            .unwrap_or_else(primary_monitor)
    }

    /// macOS-like: the cursor resting on another monitor's dock edge moves
    /// the dock there. True while watching (the loop then polls faster).
    fn follow_cursor(&mut self) -> bool {
        if self.cfg().settings.monitor != DockMonitor::Follow
            || self.monitors.len() < 2
            || self.drag.is_some()
            || self.launcher.is_some()
        {
            self.edge = None;
            return false;
        }
        let mut pt = POINT::default();
        // SAFETY: fills a plain struct.
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return true;
        }
        let rects: Vec<[i32; 4]> = self.monitors.iter().map(|m| m.0).collect();
        match dock::edge_monitor(&rects, (pt.x, pt.y), self.position()) {
            Some(i) if i != self.monitor.min(self.monitors.len() - 1) => match self.edge {
                Some((j, since)) if j == i => {
                    if since.elapsed() >= Duration::from_millis(dock::EDGE_DWELL_MS) {
                        self.edge = None;
                        self.monitor = i;
                        if let Some(r) = self.shown.as_mut().and_then(|s| s.renderer.as_mut()) {
                            r.clear_icons();
                        }
                        self.relayout();
                    }
                }
                _ => self.edge = Some((i, Instant::now())),
            },
            _ => self.edge = None,
        }
        true
    }

    fn toggle_launcher(&mut self) {
        if let Some(l) = self.launcher.as_mut() {
            l.close();
            return;
        }
        // The click on Start deactivated (and so closed) the launcher just now.
        if self
            .launcher_closed
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
        {
            return;
        }
        let Some(sh) = self.shown.as_ref() else {
            return;
        };
        let from = self.start_screen.unwrap_or_else(|| {
            let [l, t, r, b] = sh.rect;
            let cx = (l + r) as f32 / 2.0;
            [cx - 20.0, t as f32, cx + 20.0, b as f32]
        });
        self.catalog.refresh();
        match crate::launcher::Launcher::open(
            from,
            sh.monitor,
            self.position(),
            sh.scale,
            self.cfg().labels.clone(),
            &self.catalog,
        ) {
            Ok(l) => self.launcher = Some(l),
            Err(e) => log::warn!("dock: launcher failed to open: {e}"),
        }
    }

    fn launcher_input(&mut self, input: crate::launcher::LauncherInput) {
        use crate::launcher::Action;
        // The system Start may grab the focus right after a Win press; that
        // is not the user clicking elsewhere.
        if input == crate::launcher::LauncherInput::Deactivate
            && self
                .win_pressed
                .is_some_and(|t| t.elapsed() < Duration::from_millis(1500))
        {
            return;
        }
        let Some(l) = self.launcher.as_mut() else {
            return;
        };
        match l.handle(input, &self.catalog) {
            Action::None => {}
            Action::Close => l.close(),
            Action::Launch(path) => {
                if !apps::launch(&path) {
                    log::warn!("launcher: could not open {path}");
                }
                l.close();
            }
            Action::OpenApp => {
                l.close();
                (self.events)(DockEvent::OpenApp);
            }
            Action::Run(exe, args) => {
                l.close();
                apps::run_hidden(exe, args);
            }
        }
    }

    fn context_menu(&mut self, i: usize) {
        const OPEN: u32 = 1;
        const PIN: u32 = 2;
        const UNPIN: u32 = 3;
        const CLOSE: u32 = 4;
        const SETTINGS: u32 = 5;
        const OPEN_APP: u32 = 6;
        let labels = self.cfg().labels.clone();
        let slot = self.slots.get(i).cloned();
        let mut items: Vec<(u32, String, bool)> = Vec::new();
        if let Some(slot) = slot
            .as_ref()
            .filter(|s| matches!(s.kind, SlotKind::Pinned | SlotKind::Running))
        {
            items.push((OPEN, labels.open_new.clone(), true));
            if slot.kind == SlotKind::Pinned {
                items.push((UNPIN, labels.unpin.clone(), true));
            } else {
                items.push((PIN, labels.pin.clone(), true));
            }
            if !slot.windows.is_empty() {
                items.push((0, String::new(), true));
                let text = if slot.windows.len() == 1 {
                    labels.close_window.clone()
                } else {
                    labels
                        .close_all
                        .replace("{n}", &slot.windows.len().to_string())
                };
                items.push((CLOSE, text, true));
            }
            items.push((0, String::new(), true));
        }
        items.push((OPEN_APP, labels.open_app.clone(), true));
        items.push((SETTINGS, labels.settings.clone(), true));

        let mut pt = POINT::default();
        // SAFETY: fills a plain struct.
        let _ = unsafe { GetCursorPos(&mut pt) };
        let chosen = match self.shown.as_ref() {
            Some(sh) => sh.window.menu(&items, pt.x, pt.y),
            None => 0,
        };
        let sink = self.events.clone();
        match (chosen, slot) {
            (OPEN, Some(s)) => self.launch(&s),
            (PIN, Some(s)) => sink(DockEvent::Pin(DockItem {
                path: s.path.clone(),
                name: s.name.clone(),
                target: String::new(),
            })),
            (UNPIN, Some(s)) => sink(DockEvent::Unpin(s.path.clone())),
            (CLOSE, Some(s)) => {
                for w in &s.windows {
                    apps::close_window(*w);
                }
            }
            (SETTINGS, _) => sink(DockEvent::OpenSettings),
            (OPEN_APP, _) => sink(DockEvent::OpenApp),
            _ => {}
        }
        self.pointer = None;
        self.dirty = true;
    }
}

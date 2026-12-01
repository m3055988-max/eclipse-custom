//! The dock thread: state, scanning, input, animation and drawing.

use crate::render::{Frame, IconDraw, Renderer};
use crate::window::{self, primary_monitor, DockWindow, Input, WM_APPBAR};
use crate::{DockConfig, DockEvent, EventSink};
use ec_core::dock::{
    self, bounce, ease, hit, over_dock, place, slots, target_scales, DockItem, DockPosition,
    Metrics, Placement, RunningApp, Slot, SlotKind, BOUNCE_SECONDS,
};
use ec_win::apps::{self, Edge};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetCursorPos, GetForegroundWindow, MsgWaitForMultipleObjects,
    PeekMessageW, TranslateMessage, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    GA_ROOTOWNER, MSG, PM_REMOVE, QS_ALLINPUT, WINEVENT_OUTOFCONTEXT,
};

const SCAN_EVERY: Duration = Duration::from_millis(1000);
const FRAME: Duration = Duration::from_millis(16);

thread_local! {
    static RESCAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
}

pub fn run(rx: Receiver<DockConfig>, thread_id: Arc<AtomicU32>, events: EventSink) {
    // SAFETY: COM for this thread (shell icons, shortcuts).
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // SAFETY: plain query.
    thread_id.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
    let mut s = State {
        config: None,
        shown: None,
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
    };

    loop {
        // Drain config updates.
        loop {
            match rx.try_recv() {
                Ok(c) => {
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
                    return;
                }
            }
        }

        let visible = s.config.as_ref().is_some_and(|c| c.visible);
        if !visible {
            s.shown = None;
            s.pointer = None;
            pump();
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

        if animating {
            wait(FRAME);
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
        let (monitor, scale) = primary_monitor();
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
        self.shown = Some(Shown {
            window,
            renderer: None,
            rect,
            monitor,
            scale,
            appbar,
            hook: (!hook.is_invalid()).then_some(hook),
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
        let start = self.cfg().labels.start.clone();
        let new_slots = slots(&self.cfg().settings, &running, &start);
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
        moving || !self.bounces.is_empty()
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
                .filter(|s| s.kind != SlotKind::Start && !r.has_icon(&s.key))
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
            let running = !slot.windows.is_empty();
            let in_front = self.front.is_some_and(|f| slot.windows.contains(&f));
            let dot = self.to_window(place.center, m.margin + m.pad * 0.45, w, h);
            icons.push(IconDraw {
                key: &slot.key,
                rect,
                start: slot.kind == SlotKind::Start,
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
            Input::Left(x, y) => {
                if let Some(i) = self.slot_at(x, y) {
                    self.click(i);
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
                if let Some(r) = self.shown.as_mut().and_then(|s| s.renderer.as_mut()) {
                    r.clear_icons();
                }
                self.relayout();
            }
            Input::Fullscreen(on) => {
                self.fullscreen = on;
                self.update_visibility();
            }
        }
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
            SlotKind::Start => apps::open_start_menu(),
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

    fn context_menu(&mut self, i: usize) {
        const OPEN: u32 = 1;
        const PIN: u32 = 2;
        const UNPIN: u32 = 3;
        const CLOSE: u32 = 4;
        const SETTINGS: u32 = 5;
        let labels = self.cfg().labels.clone();
        let slot = self.slots.get(i).cloned();
        let mut items: Vec<(u32, String, bool)> = Vec::new();
        if let Some(slot) = slot.as_ref().filter(|s| s.kind != SlotKind::Start) {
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
            _ => {}
        }
        self.pointer = None;
        self.dirty = true;
    }
}

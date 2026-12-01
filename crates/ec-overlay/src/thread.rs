//! The overlay thread: owns all windows and GPU resources.

use crate::graphics::{Graphics, Surface};
use crate::monitors::{self, MonitorRect};
use crate::OverlayConfig;
use ec_core::particles::{Bounds, Field, FieldParams};
use ec_core::settings::TrailStyle;
use ec_core::trail::{Trail, TrailKind};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

/// How often monitors, the calendar month and the z-order are re-checked.
const HOUSEKEEPING: Duration = Duration::from_secs(2);
/// Back-off after the GPU could not be initialized.
const RETRY_DELAY: Duration = Duration::from_secs(5);

struct Screen {
    rect: MonitorRect,
    field: Field,
    trail: Trail,
    surface: Option<Surface>,
    /// Something was drawn last frame (an empty frame must still be
    /// presented once to clear it).
    drew: bool,
}

fn trail_kind(style: TrailStyle, config: &OverlayConfig, month: u32) -> Option<TrailKind> {
    match style {
        TrailStyle::None => None,
        TrailStyle::Season => Some(TrailKind::Season(config.season.resolve(month))),
        TrailStyle::Sparks => Some(TrailKind::Sparks),
        TrailStyle::Rainbow => Some(TrailKind::Rainbow),
        TrailStyle::Stars => Some(TrailKind::Stars),
    }
}

fn cursor_position() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: fills a plain struct; physical pixels (per-monitor DPI aware app).
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

fn bounds(rect: &MonitorRect) -> Bounds {
    Bounds {
        width: rect.width() as f32,
        height: rect.height() as f32,
        floor: rect.floor() as f32,
    }
}

fn local_month() -> u32 {
    // SAFETY: returns a plain struct.
    u32::from(unsafe { GetLocalTime() }.wMonth)
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

fn field_params(config: &OverlayConfig, month: u32) -> FieldParams {
    FieldParams {
        season: config.season.resolve(month),
        density: config.density,
        speed: config.speed,
        wind: config.wind,
        size: config.size,
        accumulation: config.accumulation,
    }
}

fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: standard non-blocking message pump for this thread's windows.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn run(rx: Receiver<OverlayConfig>) {
    let mut config: Option<OverlayConfig> = None;
    let mut screens: Vec<Screen> = Vec::new();
    let mut gfx: Option<Graphics> = None;
    let mut gfx_software: Option<bool> = None;
    let mut month = local_month();
    let mut last_housekeeping: Option<Instant> = None;
    let mut last_frame = Instant::now();

    loop {
        // Idle: release every window and GPU resource, then sleep until told
        // otherwise. The simulation state in `screens` is kept.
        if !config.is_some_and(|c| c.visible()) {
            for s in &mut screens {
                s.surface = None;
            }
            gfx = None;
            pump_messages();
            match rx.recv() {
                Ok(c) => config = Some(c),
                Err(_) => return,
            }
            last_frame = Instant::now();
            last_housekeeping = None;
            continue;
        }

        loop {
            match rx.try_recv() {
                Ok(c) => config = Some(c),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        let Some(cfg) = config.filter(|c| c.visible()) else {
            continue;
        };

        let now = Instant::now();
        if last_housekeeping.is_none_or(|t| now.duration_since(t) >= HOUSEKEEPING) {
            last_housekeeping = Some(now);
            month = local_month();
            let rects = monitors::enumerate();
            let current: Vec<MonitorRect> = screens.iter().map(|s| s.rect).collect();
            if rects != current {
                screens = rects
                    .into_iter()
                    .map(|rect| Screen {
                        field: Field::new(bounds(&rect), field_params(&cfg, month), seed()),
                        trail: Trail::new(seed()),
                        rect,
                        surface: None,
                        drew: false,
                    })
                    .collect();
            }
            for s in &screens {
                if let Some(surface) = &s.surface {
                    surface.raise();
                }
            }
        }

        let params = field_params(&cfg, month);
        for s in &mut screens {
            if s.field.params() != params {
                s.field.set_params(params);
            }
        }

        if gfx_software != Some(cfg.software_rendering) {
            // Renderer switched: rebuild all GPU resources on the new device.
            for s in &mut screens {
                s.surface = None;
            }
            gfx = None;
        }
        if gfx.is_none() {
            match Graphics::new(cfg.software_rendering) {
                Ok(g) => {
                    gfx = Some(g);
                    gfx_software = Some(cfg.software_rendering);
                }
                Err(e) => {
                    log::warn!("overlay: graphics init failed: {e}");
                    std::thread::sleep(RETRY_DELAY);
                    continue;
                }
            }
        }
        let Some(g) = gfx.as_mut() else { continue };

        let dt = now.duration_since(last_frame).as_secs_f32();
        last_frame = now;
        let kind = trail_kind(cfg.trail, &cfg, month);
        let cursor = kind.and(cursor_position());
        let mut failed = false;
        for s in &mut screens {
            if s.surface.is_none() {
                match Surface::new(g, &s.rect) {
                    Ok(surface) => s.surface = Some(surface),
                    Err(e) => {
                        log::warn!("overlay: surface creation failed: {e}");
                        failed = true;
                        break;
                    }
                }
            }
            let field = if cfg.seasonal_visible() {
                s.field.step(dt);
                Some(&s.field)
            } else {
                None
            };
            if let Some(kind) = kind {
                let r = s.rect.monitor;
                let local = cursor
                    .filter(|&(x, y)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                    .map(|(x, y)| ((x - r.left) as f32, (y - r.top) as f32));
                s.trail.step(dt, local, kind, cfg.size);
            }
            // Trail only, nothing moving: skip drawing (after one clearing frame).
            let has_content = field.is_some() || !s.trail.is_empty();
            if !has_content && !s.drew {
                continue;
            }
            s.drew = has_content;
            if let Some(surface) = &s.surface {
                if let Err(e) = g.render(surface, field, s.trail.particles()) {
                    // Device lost or removed: rebuild everything next frame.
                    log::warn!("overlay: render failed: {e}");
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            for s in &mut screens {
                s.surface = None;
            }
            gfx = None;
            std::thread::sleep(Duration::from_millis(500));
        }

        pump_messages();

        // Rust's sleep uses a high-resolution waitable timer on Windows,
        // so frame pacing does not need timeBeginPeriod.
        let frame = Duration::from_secs_f32(1.0 / cfg.fps.clamp(1, 240) as f32);
        let elapsed = now.elapsed();
        if elapsed < frame {
            std::thread::sleep(frame - elapsed);
        }
    }
}

//! The overlay thread: owns all windows and GPU resources.

use crate::graphics::{Graphics, Surface};
use crate::monitors::{self, MonitorRect};
use crate::OverlayConfig;
use ec_core::particles::{Bounds, Field, FieldParams};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;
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
    surface: Option<Surface>,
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
                        rect,
                        surface: None,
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
                    eprintln!("overlay: graphics init failed: {e}");
                    std::thread::sleep(RETRY_DELAY);
                    continue;
                }
            }
        }
        let Some(g) = gfx.as_mut() else { continue };

        let dt = now.duration_since(last_frame).as_secs_f32();
        last_frame = now;
        let mut failed = false;
        for s in &mut screens {
            if s.surface.is_none() {
                match Surface::new(g, &s.rect) {
                    Ok(surface) => s.surface = Some(surface),
                    Err(e) => {
                        eprintln!("overlay: surface creation failed: {e}");
                        failed = true;
                        break;
                    }
                }
            }
            s.field.step(dt);
            if let Some(surface) = &s.surface {
                if let Err(e) = g.render(surface, &s.field) {
                    // Device lost or removed: rebuild everything next frame.
                    eprintln!("overlay: render failed: {e}");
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

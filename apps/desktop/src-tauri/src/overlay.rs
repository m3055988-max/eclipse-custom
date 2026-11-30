//! Feeds the seasonal overlay from the settings and the governor.

use crate::governor::Governor;
use crate::session::Session;
use crate::state::AppState;
use ec_core::session::Module;
use ec_core::settings::Settings;
use ec_overlay::{Overlay, OverlayConfig};
use tauri::{AppHandle, Manager, Runtime};

pub struct OverlayService(Overlay);

impl OverlayService {
    pub fn spawn() -> Self {
        Self(Overlay::spawn())
    }
}

fn percent(value: u32) -> f32 {
    value as f32 / 100.0
}

pub fn config(settings: &Settings, running: bool) -> OverlayConfig {
    OverlayConfig {
        enabled: settings.effects_enabled,
        running,
        season: settings.season_choice,
        fps: settings.load_level.fps(),
        // The load level scales the user's density choice.
        density: percent(settings.load_level.density_percent()) * percent(settings.effect_density),
        speed: percent(settings.effect_speed),
        wind: settings.effect_wind as f32 / 100.0,
        size: percent(settings.effect_size),
        accumulation: settings.snow_accumulation,
        software_rendering: settings.effects_software_rendering,
        trail: settings.cursor_trail,
    }
}

/// Sends the current configuration to the overlay thread.
pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    let settings = app.state::<AppState>().snapshot();
    let session = app.state::<Session>();
    // A quarantined overlay stays off until the user turns it back on.
    let running = !session.is_quarantined(Module::Overlay)
        && app
            .state::<Governor>()
            .status()
            .is_some_and(|s| s.run.is_running());
    let cfg = config(&settings, running);
    // Recorded before the overlay starts, so a crash can be pinned on it.
    session.set_module_active(Module::Overlay, cfg.visible());
    app.state::<OverlayService>().0.update(cfg);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ec_core::governor::LoadLevel;

    #[test]
    fn load_level_scales_user_density() {
        let s = Settings {
            load_level: LoadLevel::Low,
            effect_density: 200,
            ..Settings::default()
        };
        let c = config(&s, true);
        assert!((c.density - 1.0).abs() < 1e-6);
        assert_eq!(c.fps, 24);
    }

    #[test]
    fn percent_fields_are_converted() {
        let s = Settings {
            effect_speed: 150,
            effect_wind: -40,
            effect_size: 80,
            ..Settings::default()
        };
        let c = config(&s, false);
        assert!((c.speed - 1.5).abs() < 1e-6);
        assert!((c.wind + 0.4).abs() < 1e-6);
        assert!((c.size - 0.8).abs() < 1e-6);
        assert!(!c.running && c.enabled);
    }
}

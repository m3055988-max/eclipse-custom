//! "Reset everything", diagnostics export and the load badge.

use crate::governor::{self, Governor};
use crate::session::Session;
use crate::state::AppState;
use crate::{cursors, hotkey, overlay, tray};
use ec_core::diagnostics::{report, Section};
use ec_core::journal::Area;
use ec_core::settings::Settings;
use ec_win::usage::{cpu_percent, sample_own_tree, UsageSample};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Manager, Runtime};

/// Restores every system change and resets the app settings, keeping the
/// interface language and imported cursor sets (ADR-0044).
pub fn reset_all<R: Runtime>(app: &AppHandle<R>) -> Result<Settings, String> {
    let started = Instant::now();
    log::info!("reset everything requested");
    let state = app.state::<AppState>();

    // Fast steps first: if the app is closed during the slow cursor refresh,
    // autostart and settings are already reset.
    // 1. Autostart (HKCU Run entry).
    if crate::autostart::is_enabled(app) {
        crate::autostart::disable(app).map_err(|e| format!("autostart: {e}"))?;
        log::info!("reset: autostart disabled");
    }

    // 2. App settings back to defaults (cursor fields follow the restore below).
    let mut settings = state.update_settings(|s| {
        let keep_language = s.language;
        let keep_hint = s.tray_hint_shown;
        let keep_cursor = (s.cursor_set.clone(), s.cursor_size);
        *s = Settings {
            language: keep_language,
            tray_hint_shown: keep_hint,
            cursor_set: keep_cursor.0,
            cursor_size: keep_cursor.1,
            ..Settings::default()
        };
    })?;
    hotkey::apply(app, settings.pause_hotkey_enabled);
    tray::refresh_menu(app, settings.language, settings.effects_paused);
    governor::recompute(app, true);
    overlay::sync(app);
    hotkey::apply_discord(app, settings.discord.hotkey_enabled);
    crate::discord::sync(app);
    crate::dock::sync(app);
    crate::glass::sync(app);
    log::info!("reset: settings reset");

    // 3. Everything the journal knows about (cursor scheme and size); this
    //    broadcasts SPI_SETCURSORS and may take a few seconds.
    if state.journal().has_area(Area::Cursors) {
        settings = cursors::restore(app)?;
        log::info!("reset: cursors restored");
    }
    log::info!(
        "reset everything done in {} ms",
        started.elapsed().as_millis()
    );
    Ok(settings)
}

/// Builds the redacted diagnostics report and writes it to `path`.
pub fn export_diagnostics<R: Runtime>(app: &AppHandle<R>, path: &str) -> Result<(), String> {
    let state = app.state::<AppState>();

    let app_info = format!(
        "Eclipse Custom {}\n{}\nLogical processors: {}",
        app.package_info().version,
        ec_win::windows_version(),
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0),
    );
    let sections = [
        Section {
            title: "App and system",
            body: app_info,
        },
        Section {
            title: "Launches (session.json)",
            body: app.state::<Session>().history_json(),
        },
        Section {
            title: "Effects status",
            body: json(&app.state::<Governor>().status()),
        },
        Section {
            title: "Settings",
            body: json(&state.snapshot()),
        },
        Section {
            title: "State journal (original system values)",
            body: json(&*state.journal()),
        },
        Section {
            title: "Log (last 300 lines)",
            body: crate::logger::tail(300).join("\n"),
        },
    ];
    let text = report(
        &sections,
        std::env::var("USERPROFILE").ok().as_deref(),
        std::env::var("USERNAME").ok().as_deref(),
    );
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    log::info!("diagnostics exported");
    Ok(())
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

#[derive(Default)]
pub struct UsageMeter {
    prev: Mutex<Option<(UsageSample, Instant)>>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Percent of all logical cores since the previous call (None on the first).
    pub cpu_percent: Option<f64>,
    pub memory_mb: f64,
    pub processes: u32,
}

impl UsageMeter {
    pub fn sample(&self) -> Usage {
        let now = Instant::now();
        let cur = sample_own_tree();
        let mut prev = self.prev.lock().unwrap_or_else(|e| e.into_inner());
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let cpu =
            prev.map(|(p, t)| cpu_percent(&p, &cur, now.duration_since(t).as_secs_f64(), cores));
        *prev = Some((cur, now));
        Usage {
            cpu_percent: cpu,
            memory_mb: cur.private_bytes as f64 / (1024.0 * 1024.0),
            processes: cur.processes,
        }
    }
}

/// `eclipse-custom.exe --uninstall`, run by the uninstaller: gives back every
/// system change the journal knows about, so removing the app leaves Windows
/// the way it was. Effects are never started in this mode.
pub fn uninstall_cleanup<R: Runtime>(app: &AppHandle<R>) {
    log::info!("uninstall cleanup requested");
    if crate::autostart::is_enabled(app) {
        match crate::autostart::disable(app) {
            Ok(()) => log::info!("uninstall: autostart removed"),
            Err(e) => log::warn!("uninstall: autostart not removed: {e}"),
        }
    }
    crate::dock::shutdown(app);
    crate::glass::shutdown(app);
    if let Some(discord) = app.try_state::<crate::discord::DiscordService>() {
        discord.shutdown();
    }
    if app.state::<AppState>().journal().has_area(Area::Cursors) {
        match cursors::restore(app) {
            Ok(_) => log::info!("uninstall: cursors restored"),
            Err(e) => log::warn!("uninstall: cursors not restored: {e}"),
        }
    }
    log::info!("uninstall cleanup done");
}

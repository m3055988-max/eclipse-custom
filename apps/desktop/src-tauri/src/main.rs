// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod i18n;
mod state;
mod tray;
mod window;

use ec_core::settings::SettingsStore;
use state::AppState;
use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// Passed by the autostart entry so the app starts silently in the tray.
const MINIMIZED_ARG: &str = "--minimized";

fn main() {
    let app = tauri::Builder::default()
        // Must be registered first: a second launch focuses the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data_dir = app.path().data_dir()?.join("EclipseCustom");
            let store = SettingsStore::new(&data_dir);
            let outcome = store.load()?;
            if let Some(backup) = &outcome.corrupt_backup {
                eprintln!("settings file was corrupt, moved to {}", backup.display());
            }
            if !outcome.reset_fields.is_empty() {
                eprintln!(
                    "invalid settings reset to defaults: {:?}",
                    outcome.reset_fields
                );
            }

            let mut settings = outcome.settings;
            // The registry is the source of truth for autostart.
            settings.autostart = app.autolaunch().is_enabled().unwrap_or(false);
            let lang = settings.language;
            app.manage(AppState::new(store, settings));

            tray::create(app.handle(), lang)?;

            let start_minimized = std::env::args().any(|a| a == MINIMIZED_ARG);
            if !start_minimized {
                window::show_main_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::update_settings,
            commands::set_autostart,
            commands::app_info,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Tauri application");

    app.run(|_app, event| {
        // Closing the last window must not quit: the app lives on in the tray.
        // An explicit app.exit(code) carries Some(code) and is let through.
        if let RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit();
        }
    });
}

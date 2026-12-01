// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod commands;
mod cursors;
mod discord;
mod dock;
mod glass;
mod governor;
mod hotkey;
mod i18n;
mod logger;
mod maintenance;
mod overlay;
mod session;
mod state;
mod tray;
mod updater;
mod widget;
mod window;

use ec_core::journal::JournalStore;
use ec_core::session::SessionStore;
use ec_core::settings::SettingsStore;
use state::AppState;
use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// Passed by the autostart entry so the app starts silently in the tray.
const MINIMIZED_ARG: &str = "--minimized";
/// Asks an already running instance to exit cleanly.
const QUIT_ARG: &str = "--quit";
/// Run by the uninstaller: undo every system change, then exit.
const UNINSTALL_ARG: &str = "--uninstall";

/// Undoes live changes (Discord status, dock and taskbar, window glass) and
/// marks the run as clean. Also used before an update ends the process.
pub fn prepare_exit<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    app.state::<discord::DiscordService>().shutdown();
    dock::shutdown(app);
    glass::shutdown(app);
    app.state::<session::Session>().clean_exit();
    log::info!("clean exit");
}

fn main() {
    let app = tauri::Builder::default()
        // Must be registered first: a second launch focuses the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == UNINSTALL_ARG) {
                maintenance::uninstall_cleanup(app);
                app.exit(0);
            } else if args.iter().any(|a| a == QUIT_ARG) {
                // `eclipse-custom.exe --quit`: clean exit of the running
                // instance (used by tests and the installer).
                app.exit(0);
            } else {
                window::show_main_window(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(hotkey::plugin())
        .setup(|app| {
            // `--quit` reaching setup means no other instance was running
            // (otherwise single-instance forwarded it and exited): nothing to do.
            if std::env::args().any(|a| a == QUIT_ARG) {
                std::process::exit(0);
            }
            let data_dir = app.path().data_dir()?.join("EclipseCustom");
            let local_dir = app.path().local_data_dir()?.join("EclipseCustom");
            logger::init(&local_dir.join("logs"));
            log::info!("Eclipse Custom {} starting", app.package_info().version);
            app.manage(session::Session::start(SessionStore::new(&data_dir)));
            app.manage(maintenance::UsageMeter::default());
            app.manage(updater::Pending::default());
            let store = SettingsStore::new(&data_dir);
            let outcome = store.load()?;
            if let Some(backup) = &outcome.corrupt_backup {
                log::warn!("settings file was corrupt, moved to {}", backup.display());
            }
            if let Some(from) = outcome.migrated_from {
                log::info!("settings migrated from schema v{from}");
            }
            if outcome.newer_schema {
                log::warn!("settings were written by a newer version; unknown fields are kept");
            }
            if !outcome.reset_fields.is_empty() {
                log::warn!(
                    "invalid settings reset to defaults: {:?}",
                    outcome.reset_fields
                );
            }

            let mut settings = outcome.settings;
            settings.sanitize();
            // The registry is the source of truth for autostart and pointer size.
            settings.autostart = app.autolaunch().is_enabled().unwrap_or(false);
            settings.cursor_size = cursors::current_size_step();
            let (lang, paused, hotkey_enabled) = (
                settings.language,
                settings.effects_paused,
                settings.pause_hotkey_enabled,
            );
            window::init_ui_acceleration(settings.ui_hardware_acceleration);

            let journal_store = JournalStore::new(&data_dir);
            let journal = journal_store.load().unwrap_or_else(|e| {
                // Keep the unreadable file for manual recovery; never overwrite it.
                let aside = journal_store.path().with_extension("corrupt.json");
                let _ = std::fs::rename(journal_store.path(), &aside);
                log::warn!(
                    "state journal unreadable ({e}), moved to {}",
                    aside.display()
                );
                Default::default()
            });
            app.manage(AppState::new(store, settings, journal_store, journal));
            app.manage(governor::Governor::new());
            app.manage(overlay::OverlayService::spawn());
            app.manage(discord::DiscordService::spawn(app.handle().clone()));
            app.manage(dock::DockService::spawn(app.handle().clone()));
            app.manage(widget::WidgetService::spawn(app.handle().clone()));
            app.manage(glass::GlassService::spawn());

            if std::env::args().any(|a| a == UNINSTALL_ARG) {
                // No other instance was running: clean up from the journal
                // (a crashed run may have left the taskbar or cursors changed).
                maintenance::uninstall_cleanup(app.handle());
                app.state::<session::Session>().clean_exit();
                std::process::exit(0);
            }

            tray::create(app.handle(), lang, paused)?;
            hotkey::apply(app.handle(), hotkey_enabled);
            let discord_hotkey = app.state::<AppState>().snapshot().discord.hotkey_enabled;
            hotkey::apply_discord(app.handle(), discord_hotkey);
            discord::sync(app.handle());
            // Also gives the taskbar back if a crashed run left it hidden.
            dock::sync(app.handle());
            glass::sync(app.handle());

            let handle = app.handle().clone();
            let end_handle = app.handle().clone();
            ec_win::spawn_system_watcher(
                move |signals| governor::on_signals(&handle, signals),
                // Sign-out, restart or shutdown is a clean end, not a crash.
                move || end_handle.state::<session::Session>().clean_exit(),
            );
            cursors::spawn_seasonal_watch(app.handle().clone());
            updater::check_on_startup(app.handle());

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
            commands::get_governor_status,
            commands::set_effects_paused,
            commands::list_window_processes,
            commands::list_cursor_sets,
            commands::apply_cursor_set,
            commands::set_cursor_size,
            commands::restore_cursors,
            commands::import_cursor_set,
            commands::get_startup_info,
            commands::leave_safe_mode,
            commands::release_module,
            commands::get_platform_info,
            commands::get_discord_status,
            commands::get_windhawk_status,
            commands::check_update,
            commands::install_update,
            commands::open_windhawk,
            commands::validate_preset,
            commands::preview_activity,
            commands::reset_all,
            commands::export_diagnostics,
            commands::get_resource_usage,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Tauri application");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            prepare_exit(app);
        }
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

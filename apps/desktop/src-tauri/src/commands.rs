use crate::governor::{self, Governor, GovernorStatus};
use crate::hotkey;
use crate::overlay;
use crate::state::AppState;
use crate::tray;
use ec_core::settings::{Settings, SCHEMA_VERSION};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.snapshot()
}

/// Replaces the settings with `settings` and persists them.
///
/// Fields owned by the backend are kept from the current state, never taken
/// from the UI: `schemaVersion`, `autostart` (registry), `effectsPaused`
/// (tray/hotkey may change it concurrently) and `trayHintShown`.
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Settings, String> {
    settings.sanitize();
    let (language_changed, hotkey_changed) = {
        let mut current = state.settings();
        settings.schema_version = SCHEMA_VERSION;
        settings.autostart = current.autostart;
        settings.effects_paused = current.effects_paused;
        settings.tray_hint_shown = current.tray_hint_shown;
        state.store.save(&settings).map_err(|e| e.to_string())?;
        let changes = (
            current.language != settings.language,
            current.pause_hotkey_enabled != settings.pause_hotkey_enabled,
        );
        *current = settings.clone();
        changes
    };
    if language_changed {
        tray::refresh_menu(&app, settings.language, settings.effects_paused);
    }
    if hotkey_changed {
        hotkey::apply(&app, settings.pause_hotkey_enabled);
    }
    governor::recompute(&app, false);
    // Effect parameters (season, wind, …) don't change the governor status,
    // so the overlay is synced explicitly.
    overlay::sync(&app);
    Ok(settings)
}

#[tauri::command]
pub fn get_governor_status(app: AppHandle) -> Option<GovernorStatus> {
    app.state::<Governor>().status()
}

/// Pauses or resumes all effects by hand; returns the updated settings.
#[tauri::command]
pub fn set_effects_paused(app: AppHandle, state: State<'_, AppState>, paused: bool) -> Settings {
    governor::set_effects_paused(&app, paused);
    state.snapshot()
}

/// Executable names of apps with visible windows (suggestions for exception lists).
#[tauri::command]
pub async fn list_window_processes() -> Vec<String> {
    ec_win::list_window_processes()
}

/// Enables or disables launch at sign-in (HKCU\...\Run, no admin rights needed).
#[tauri::command]
pub fn set_autostart(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<Settings, String> {
    let launcher = app.autolaunch();
    if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    }
    .map_err(|e| e.to_string())?;

    let actual = launcher.is_enabled().unwrap_or(enabled);
    let snapshot = {
        let mut s = state.settings();
        s.autostart = actual;
        s.clone()
    };
    state.store.save(&snapshot).map_err(|e| e.to_string())?;
    Ok(snapshot)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: String,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    let state = app.state::<AppState>();
    AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: state
            .store
            .path()
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    }
}

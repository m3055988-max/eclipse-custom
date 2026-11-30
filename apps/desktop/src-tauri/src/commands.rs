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
/// `autostart` and `schemaVersion` are owned by the backend and are not taken from the UI.
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Settings, String> {
    let language_changed = {
        let mut current = state.settings();
        settings.schema_version = SCHEMA_VERSION;
        settings.autostart = current.autostart;
        state.store.save(&settings).map_err(|e| e.to_string())?;
        let changed = current.language != settings.language;
        *current = settings.clone();
        changed
    };
    if language_changed {
        tray::refresh_menu(&app, settings.language);
    }
    Ok(settings)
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

use crate::autostart;
use crate::cursors;
use crate::discord;
use crate::governor::{self, Governor, GovernorStatus};
use crate::hotkey;
use crate::maintenance;
use crate::overlay;
use crate::session::Session;
use crate::state::AppState;
use crate::tray;
use ec_core::platform::{support, Feature, Support};
use ec_core::presence::{activity, validate, FieldError, Preset};
use ec_core::session::{Module, StartupVerdict};
use ec_core::settings::{Settings, SCHEMA_VERSION};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.snapshot()
}

/// Replaces the settings with `settings` and persists them.
///
/// Fields owned by the backend are kept from the current state, never taken
/// from the UI: `schemaVersion`, `autostart` (registry), `effectsPaused`
/// (tray/hotkey may change it concurrently), `trayHintShown`, and the applied
/// `cursorSet` / `cursorSize` (changed only by the cursor commands).
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Settings, String> {
    settings.sanitize();
    let (language_changed, hotkey_changed, seasonal_changed, discord_changed) = {
        let mut current = state.settings();
        // Never downgrade a file written by a newer version; keep its
        // unknown fields (the UI doesn't know them either).
        settings.schema_version = current.schema_version.max(SCHEMA_VERSION);
        settings.extra = current.extra.clone();
        settings.autostart = current.autostart;
        settings.effects_paused = current.effects_paused;
        settings.tray_hint_shown = current.tray_hint_shown;
        settings.cursor_set = current.cursor_set.clone();
        settings.cursor_size = current.cursor_size;
        state.store.save(&settings).map_err(|e| e.to_string())?;
        let changes = (
            current.language != settings.language,
            current.pause_hotkey_enabled != settings.pause_hotkey_enabled,
            current.seasonal_cursors != settings.seasonal_cursors
                || current.season_cursor_sets != settings.season_cursor_sets
                || current.season_choice != settings.season_choice,
            current.discord != settings.discord,
        );
        *current = settings.clone();
        changes
    };
    if seasonal_changed {
        // Applying touches the registry and broadcasts; keep it off this thread.
        let app = app.clone();
        std::thread::spawn(move || cursors::sync_seasonal(&app));
    }
    if language_changed || discord_changed {
        tray::refresh_menu(&app, settings.language, settings.effects_paused);
    }
    if discord_changed {
        hotkey::apply_discord(&app, settings.discord.hotkey_enabled);
    }
    if hotkey_changed {
        hotkey::apply(&app, settings.pause_hotkey_enabled);
    }
    governor::recompute(&app, false);
    // Effect parameters (season, wind, …) don't change the governor status,
    // so the overlay is synced explicitly.
    overlay::sync(&app);
    discord::sync(&app);
    crate::dock::sync(&app);
    crate::glass::sync(&app);
    Ok(settings)
}

#[tauri::command]
pub fn get_startup_info(app: AppHandle) -> StartupVerdict {
    app.state::<Session>().verdict()
}

/// Leaves safe mode: effects and trail may run again right away.
#[tauri::command]
pub fn leave_safe_mode(app: AppHandle) -> Option<GovernorStatus> {
    app.state::<Session>().leave_safe_mode();
    governor::recompute(&app, true);
    app.state::<Governor>().status()
}

/// Turns a quarantined module back on; returns the updated verdict.
#[tauri::command]
pub fn release_module(app: AppHandle, module: Module) -> StartupVerdict {
    app.state::<Session>().release(module);
    governor::recompute(&app, true);
    overlay::sync(&app);
    app.state::<Session>().verdict()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    build: u32,
    version: String,
    features: Vec<FeatureSupport>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureSupport {
    feature: Feature,
    support: Support,
}

/// Windows build and which features it supports (version gating).
#[tauri::command]
pub async fn get_platform_info() -> PlatformInfo {
    let build = ec_win::os_build();
    PlatformInfo {
        build,
        version: ec_win::windows_version(),
        features: Feature::ALL
            .into_iter()
            .map(|feature| FeatureSupport {
                feature,
                support: support(feature, build),
            })
            .collect(),
    }
}

#[tauri::command]
pub async fn reset_all(app: AppHandle) -> Result<Settings, String> {
    maintenance::reset_all(&app).inspect_err(|e| log::warn!("reset_all failed: {e}"))
}

#[tauri::command]
pub async fn export_diagnostics(app: AppHandle, path: String) -> Result<(), String> {
    maintenance::export_diagnostics(&app, &path)
        .inspect_err(|e| log::warn!("export_diagnostics failed: {e}"))
}

#[tauri::command]
pub fn get_resource_usage(app: AppHandle) -> maintenance::Usage {
    app.state::<maintenance::UsageMeter>().sample()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindhawkStatus {
    pub installed: bool,
}

#[tauri::command]
pub fn get_windhawk_status() -> WindhawkStatus {
    WindhawkStatus {
        installed: ec_win::glass::windhawk_path().is_some(),
    }
}

/// Opens Windhawk, or one of a fixed set of web pages (never an arbitrary URL).
#[tauri::command]
pub fn open_windhawk(target: String) -> Result<(), String> {
    let path = match target.as_str() {
        "app" => ec_win::glass::windhawk_path().ok_or("Windhawk is not installed")?,
        "site" => "https://windhawk.net/".into(),
        "start-menu-styler" => "https://windhawk.net/mods/windows-11-start-menu-styler".into(),
        "explorer-styler" => "https://windhawk.net/mods/windows-11-file-explorer-styler".into(),
        _ => return Err("unknown target".into()),
    };
    if ec_win::apps::launch(&path) {
        Ok(())
    } else {
        Err(format!("could not open {path}"))
    }
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<crate::updater::UpdateInfo>, String> {
    crate::updater::check(&app).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    crate::updater::install(&app).await
}

#[tauri::command]
pub fn get_discord_status(app: AppHandle) -> discord::UiStatus {
    discord::ui_status(&app)
}

/// Field problems of a preset (the UI shows them next to the fields).
#[tauri::command]
pub fn validate_preset(preset: Preset) -> Vec<FieldError> {
    validate(&preset)
}

/// The activity a preset would send right now, for the live preview.
#[tauri::command]
pub async fn preview_activity(app: AppHandle, preset: Preset) -> serde_json::Value {
    let settings = app.state::<AppState>().snapshot();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    activity(&preset, &discord::vars(&app, &settings), now, now)
}

#[tauri::command]
pub async fn list_cursor_sets(app: AppHandle) -> Result<Vec<cursors::CursorSetInfo>, String> {
    cursors::list(&app)
}

#[tauri::command]
pub async fn apply_cursor_set(app: AppHandle, id: String) -> Result<Settings, String> {
    cursors::apply(&app, &id).inspect_err(|e| log::warn!("apply_cursor_set failed: {e}"))
}

#[tauri::command]
pub async fn set_cursor_size(app: AppHandle, step: u32) -> Result<Settings, String> {
    cursors::set_size(&app, step).inspect_err(|e| log::warn!("set_cursor_size failed: {e}"))
}

#[tauri::command]
pub async fn restore_cursors(app: AppHandle) -> Result<Settings, String> {
    cursors::restore(&app).inspect_err(|e| log::warn!("restore_cursors failed: {e}"))
}

#[tauri::command]
pub async fn import_cursor_set(
    app: AppHandle,
    folder: String,
) -> Result<cursors::CursorSetInfo, String> {
    cursors::import(&app, std::path::Path::new(&folder))
        .inspect_err(|e| log::warn!("import_cursor_set failed: {e}"))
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
    if enabled {
        autostart::enable(&app)?;
    } else {
        autostart::disable(&app)?;
    }
    let actual = autostart::is_enabled(&app);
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

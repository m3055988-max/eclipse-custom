//! Launch at sign-in (HKCU Run entry via the autostart plugin).

use tauri::{AppHandle, Runtime};
use tauri_plugin_autostart::ManagerExt;

/// Explorer records a per-entry enabled/disabled flag here once a Run entry
/// exists; the plugin does not remove it, so we do (no traces left behind).
const STARTUP_APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub fn is_enabled<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

pub fn enable<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    app.autolaunch().enable().map_err(|e| e.to_string())
}

pub fn disable<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    app.autolaunch().disable().map_err(|e| e.to_string())?;
    let name = app.package_info().name.clone();
    ec_win::cursors::delete_value(STARTUP_APPROVED_KEY, &name).map_err(|e| e.to_string())
}

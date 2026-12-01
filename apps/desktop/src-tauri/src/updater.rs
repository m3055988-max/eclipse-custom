//! Opt-in updates from GitHub Releases. The installer is checked against the
//! release public key in tauri.conf.json before it runs (ADR-0075).

use crate::i18n::{tr, Key};
use crate::state::AppState;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};

/// The update found by the last check, ready to install.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

pub async fn check<R: Runtime>(app: &AppHandle<R>) -> Result<Option<UpdateInfo>, String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
    });
    match &info {
        Some(i) => log::info!("update available: {}", i.version),
        None => log::info!("no update available"),
    }
    *app.state::<Pending>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = update;
    Ok(info)
}

/// Downloads and runs the installer. On success this process is ended by the
/// installer, so live system changes are undone first.
pub async fn install<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let update = app
        .state::<Pending>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .ok_or("no update to install")?;
    log::info!("downloading update {}", update.version);
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    // `install` ends the process with std::process::exit, skipping RunEvent::Exit.
    crate::prepare_exit(app);
    update.install(bytes).map_err(|e| e.to_string())
}

/// Startup check, only when the user turned it on.
pub fn check_on_startup<R: Runtime>(app: &AppHandle<R>) {
    let settings = app.state::<AppState>().snapshot();
    if !settings.check_updates {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match check(&app).await {
            Ok(Some(info)) => {
                let _ = app.emit("update-available", info.clone());
                let _ = app
                    .notification()
                    .builder()
                    .title(tr(settings.language, Key::UpdateTitle))
                    .body(
                        tr(settings.language, Key::UpdateBody).replace("{version}", &info.version),
                    )
                    .show();
            }
            Ok(None) => {}
            Err(e) => log::warn!("update check failed: {e}"),
        }
    });
}

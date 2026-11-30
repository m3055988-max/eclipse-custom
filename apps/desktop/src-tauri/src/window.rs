use crate::i18n::{tr, Key};
use crate::state::AppState;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_notification::NotificationExt;

pub const MAIN_WINDOW: &str = "main";

/// Tauri's default WebView2 arguments; overriding the arguments replaces them,
/// so they are repeated here.
const BASE_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

/// GPU acceleration of the WebView, fixed at startup: all WebViews of a process
/// must share one WebView2 environment, so the setting applies after a restart.
static UI_ACCELERATION: OnceLock<bool> = OnceLock::new();

pub fn init_ui_acceleration(enabled: bool) {
    let _ = UI_ACCELERATION.set(enabled);
}

fn browser_args() -> String {
    if UI_ACCELERATION.get().copied().unwrap_or(false) {
        BASE_BROWSER_ARGS.to_string()
    } else {
        // Software rendering: ~77 MB less while the window is open (docs/PERF.md).
        format!("{BASE_BROWSER_ARGS} --disable-gpu")
    }
}

/// Shows the main window, creating it if it was destroyed on close.
///
/// The window (and its WebView2 instance) is destroyed when hidden to the tray
/// so the resident app keeps a small memory footprint.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }

    let result = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::default())
        .title("Eclipse Custom")
        .inner_size(1120.0, 740.0)
        .min_inner_size(900.0, 600.0)
        .center()
        .theme(Some(tauri::Theme::Dark))
        .additional_browser_args(&browser_args())
        // The frontend shows the window once it has painted, avoiding a white flash.
        .visible(false)
        .build();

    match result {
        Ok(window) => {
            let app = app.clone();
            window.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { .. } = event {
                    on_main_window_close(&app);
                }
            });
        }
        Err(e) => log::warn!("failed to create main window: {e}"),
    }
}

fn on_main_window_close<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let (close_to_tray, hint_shown, lang) = {
        let s = state.settings();
        (s.close_to_tray, s.tray_hint_shown, s.language)
    };

    if !close_to_tray {
        app.exit(0);
        return;
    }

    if !hint_shown {
        let _ = app
            .notification()
            .builder()
            .title(tr(lang, Key::HintTitle))
            .body(tr(lang, Key::HintBody))
            .show();
        let snapshot = {
            let mut s = state.settings();
            s.tray_hint_shown = true;
            s.clone()
        };
        if let Err(e) = state.store.save(&snapshot) {
            log::warn!("failed to save settings: {e}");
        }
    }
    // The close proceeds and destroys the window; RunEvent::ExitRequested
    // keeps the process alive in the tray (see main.rs).
}

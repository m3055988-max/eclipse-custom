use crate::i18n::{tr, Key};
use crate::state::AppState;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_notification::NotificationExt;

pub const MAIN_WINDOW: &str = "main";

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
        Err(e) => eprintln!("failed to create main window: {e}"),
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
            eprintln!("failed to save settings: {e}");
        }
    }
    // The close proceeds and destroys the window; RunEvent::ExitRequested
    // keeps the process alive in the tray (see main.rs).
}

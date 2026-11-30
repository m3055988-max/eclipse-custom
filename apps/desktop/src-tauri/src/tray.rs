use crate::governor;
use crate::i18n::{tr, Key};
use crate::window::show_main_window;
use ec_core::settings::Language;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Runtime};

const TRAY_ID: &str = "main";
const MENU_OPEN: &str = "open";
const MENU_PAUSE: &str = "pause";
const MENU_QUIT: &str = "quit";

fn build_menu<R: Runtime>(
    app: &AppHandle<R>,
    lang: Language,
    paused: bool,
) -> tauri::Result<Menu<R>> {
    let open = MenuItem::with_id(app, MENU_OPEN, tr(lang, Key::Open), true, None::<&str>)?;
    let pause_label = tr(lang, if paused { Key::Resume } else { Key::Pause });
    let pause = MenuItem::with_id(app, MENU_PAUSE, pause_label, true, Some("Ctrl+Alt+E"))?;
    let quit = MenuItem::with_id(app, MENU_QUIT, tr(lang, Key::Quit), true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open, &sep1, &pause, &sep2, &quit])
}

pub fn create<R: Runtime>(app: &AppHandle<R>, lang: Language, paused: bool) -> tauri::Result<()> {
    let menu = build_menu(app, lang, paused)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Eclipse Custom")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => show_main_window(app),
            MENU_PAUSE => governor::toggle_effects_paused(app),
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Rebuilds the tray menu after the language or the manual pause changed.
pub fn refresh_menu<R: Runtime>(app: &AppHandle<R>, lang: Language, paused: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_menu(app, lang, paused) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

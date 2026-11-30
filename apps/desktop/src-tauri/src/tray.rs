use crate::governor;
use crate::i18n::{tr, Key};
use crate::state::AppState;
use crate::window::show_main_window;
use ec_core::settings::Language;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

const TRAY_ID: &str = "main";
const MENU_OPEN: &str = "open";
const MENU_PAUSE: &str = "pause";
const MENU_QUIT: &str = "quit";
const MENU_DISCORD_TOGGLE: &str = "discord:toggle";
const MENU_DISCORD_PRESET: &str = "discord:preset:";

fn build_menu<R: Runtime>(
    app: &AppHandle<R>,
    lang: Language,
    paused: bool,
) -> tauri::Result<Menu<R>> {
    let open = MenuItem::with_id(app, MENU_OPEN, tr(lang, Key::Open), true, None::<&str>)?;
    let pause_label = tr(lang, if paused { Key::Resume } else { Key::Pause });
    let pause = MenuItem::with_id(app, MENU_PAUSE, pause_label, true, Some("Ctrl+Alt+E"))?;
    let quit = MenuItem::with_id(app, MENU_QUIT, tr(lang, Key::Quit), true, None::<&str>)?;

    // Discord: presets as check items plus an on/off switch.
    let discord = app.state::<AppState>().snapshot().discord;
    let show = CheckMenuItem::with_id(
        app,
        MENU_DISCORD_TOGGLE,
        tr(lang, Key::DiscordShow),
        true,
        discord.enabled,
        None::<&str>,
    )?;
    let presets: Vec<CheckMenuItem<R>> = discord
        .presets
        .iter()
        .map(|p| {
            CheckMenuItem::with_id(
                app,
                format!("{MENU_DISCORD_PRESET}{}", p.id),
                &p.name,
                discord.enabled,
                discord.enabled && p.id == discord.selected,
                None::<&str>,
            )
        })
        .collect::<tauri::Result<_>>()?;
    let sub_sep = PredefinedMenuItem::separator(app)?;
    let mut items: Vec<&dyn tauri::menu::IsMenuItem<R>> = vec![&show, &sub_sep];
    for p in &presets {
        items.push(p);
    }
    let submenu = Submenu::with_items(app, tr(lang, Key::DiscordMenu), true, &items)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open, &sep1, &pause, &submenu, &sep2, &quit])
}

pub fn create<R: Runtime>(app: &AppHandle<R>, lang: Language, paused: bool) -> tauri::Result<()> {
    let menu = build_menu(app, lang, paused)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Eclipse Custom")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            match id {
                MENU_OPEN => show_main_window(app),
                MENU_PAUSE => governor::toggle_effects_paused(app),
                MENU_QUIT => app.exit(0),
                MENU_DISCORD_TOGGLE => crate::discord::toggle_enabled(app),
                _ => {
                    if let Some(preset) = id.strip_prefix(MENU_DISCORD_PRESET) {
                        crate::discord::select_preset(app, preset);
                    }
                }
            }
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

/// Rebuilds the tray menu (language, manual pause or Discord presets changed).
pub fn refresh_menu<R: Runtime>(app: &AppHandle<R>, lang: Language, paused: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_menu(app, lang, paused) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

/// Same, reading language and pause from the current settings.
pub fn refresh<R: Runtime>(app: &AppHandle<R>) {
    let s = app.state::<AppState>().snapshot();
    refresh_menu(app, s.language, s.effects_paused);
}

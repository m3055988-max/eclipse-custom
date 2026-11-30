//! Global hotkeys: Ctrl+Alt+E toggles the manual pause of all effects,
//! Ctrl+Alt+D switches to the next Discord preset.

use crate::governor;
use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

pub fn pause_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyE)
}

pub fn discord_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD)
}

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event: ShortcutEvent| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            if *shortcut == pause_shortcut() {
                governor::toggle_effects_paused(app);
            } else if *shortcut == discord_shortcut() {
                crate::discord::next_preset(app);
            }
        })
        .build()
}

/// Registers or unregisters one shortcut; returns whether it is active.
/// Another app may already own the combination: then it is reported as
/// inactive instead of failing.
fn set<R: Runtime>(app: &AppHandle<R>, shortcut: Shortcut, enabled: bool, name: &str) -> bool {
    let shortcuts = app.global_shortcut();
    match (enabled, shortcuts.is_registered(shortcut)) {
        (true, true) => true,
        (true, false) => match shortcuts.register(shortcut) {
            Ok(()) => true,
            Err(e) => {
                log::warn!("could not register {name}: {e}");
                false
            }
        },
        (false, true) => {
            let _ = shortcuts.unregister(shortcut);
            false
        }
        (false, false) => false,
    }
}

pub fn apply<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    let active = set(app, pause_shortcut(), enabled, "Ctrl+Alt+E");
    governor::set_hotkey_active(app, active);
}

pub fn apply_discord<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    set(app, discord_shortcut(), enabled, "Ctrl+Alt+D");
}

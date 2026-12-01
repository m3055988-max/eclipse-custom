//! Global Ctrl+Alt+E: toggles the manual pause of all effects.

use crate::governor;
use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

pub fn pause_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyE)
}

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event: ShortcutEvent| {
            if event.state() == ShortcutState::Pressed && *shortcut == pause_shortcut() {
                governor::toggle_effects_paused(app);
            }
        })
        .build()
}

/// Registers or unregisters the hotkey. Another app may already own the
/// combination; then the hotkey is reported as inactive instead of failing.
pub fn apply<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    let shortcuts = app.global_shortcut();
    let shortcut = pause_shortcut();
    let registered = shortcuts.is_registered(shortcut);
    let active = match (enabled, registered) {
        (true, true) => true,
        (true, false) => match shortcuts.register(shortcut) {
            Ok(()) => true,
            Err(e) => {
                log::warn!("could not register Ctrl+Alt+E: {e}");
                false
            }
        },
        (false, true) => {
            let _ = shortcuts.unregister(shortcut);
            false
        }
        (false, false) => false,
    };
    governor::set_hotkey_active(app, active);
}

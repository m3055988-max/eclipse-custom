//! Window glass: keeps the glass watcher in line with the settings.

use crate::session::Session;
use crate::state::AppState;
use ec_core::session::Module;
use ec_win::glass::GlassWatcher;
use tauri::{AppHandle, Manager, Runtime};

pub struct GlassService {
    watcher: GlassWatcher,
}

impl GlassService {
    pub fn spawn() -> Self {
        Self {
            watcher: GlassWatcher::spawn(),
        }
    }
}

pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    let Some(service) = app.try_state::<GlassService>() else {
        return;
    };
    let settings = app.state::<AppState>().snapshot();
    let session = app.state::<Session>();
    let supported = ec_core::platform::support(
        ec_core::platform::Feature::SystemBackdrop,
        ec_win::os_build(),
    )
    .usable();
    let on = settings.glass.enabled && supported && !session.is_quarantined(Module::Glass);
    session.set_module_active(Module::Glass, on);
    service.watcher.update(on.then(|| settings.glass.clone()));
}

/// On exit: give every window its own backdrop back.
pub fn shutdown<R: Runtime>(app: &AppHandle<R>) {
    if let Some(service) = app.try_state::<GlassService>() {
        service.watcher.update(None);
        // The watcher reverts on its own thread; give it a moment.
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

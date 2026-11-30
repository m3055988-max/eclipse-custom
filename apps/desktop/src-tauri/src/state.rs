use ec_core::settings::{Settings, SettingsStore};
use std::sync::{Mutex, MutexGuard};

pub struct AppState {
    pub store: SettingsStore,
    settings: Mutex<Settings>,
}

impl AppState {
    pub fn new(store: SettingsStore, settings: Settings) -> Self {
        Self {
            store,
            settings: Mutex::new(settings),
        }
    }

    /// Locks the settings. A poisoned lock still holds valid data, so recover it.
    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> Settings {
        self.settings().clone()
    }
}

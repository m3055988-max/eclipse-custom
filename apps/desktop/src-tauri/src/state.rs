use ec_core::journal::{Journal, JournalStore};
use ec_core::settings::{Settings, SettingsStore};
use std::sync::{Mutex, MutexGuard};

pub struct AppState {
    pub store: SettingsStore,
    settings: Mutex<Settings>,
    pub journal_store: JournalStore,
    journal: Mutex<Journal>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned lock still holds valid data, so recover it.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl AppState {
    pub fn new(
        store: SettingsStore,
        settings: Settings,
        journal_store: JournalStore,
        journal: Journal,
    ) -> Self {
        Self {
            store,
            settings: Mutex::new(settings),
            journal_store,
            journal: Mutex::new(journal),
        }
    }

    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        lock(&self.settings)
    }

    pub fn snapshot(&self) -> Settings {
        self.settings().clone()
    }

    /// Changes the settings in place and persists them.
    pub fn update_settings(&self, f: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
        let snapshot = {
            let mut s = self.settings();
            f(&mut s);
            s.clone()
        };
        self.store.save(&snapshot).map_err(|e| e.to_string())?;
        Ok(snapshot)
    }

    /// The State Journal. Hold the guard for the whole record → save → apply
    /// sequence so concurrent changes can't interleave.
    pub fn journal(&self) -> MutexGuard<'_, Journal> {
        lock(&self.journal)
    }
}

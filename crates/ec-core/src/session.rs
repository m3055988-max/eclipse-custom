//! Launch history and crash detection.
//!
//! A "running" flag is persisted at start and cleared on a clean exit (quit,
//! sign-out, shutdown). Finding it still set on the next start means the
//! previous run ended unexpectedly.
//!
//! Modules that run risky code (overlay now; dock, glass and Discord later)
//! report when they are active. A module that was active during two crashes
//! in a row is quarantined: it stays off across restarts until the user turns
//! it back on. When no module was active, two crashes start in safe mode
//! (everything paused for this run only).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Consecutive unexpected exits that trigger safe mode.
pub const SAFE_MODE_AFTER: u32 = 2;
/// Launches kept in the history (for diagnostics).
const HISTORY_LEN: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    /// Unix seconds.
    pub started: u64,
    pub ended: Option<u64>,
    /// `None` while running or when the run crashed.
    pub clean: Option<bool>,
}

/// Parts of the app that can be quarantined after crashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Module {
    /// Seasonal effects and cursor trail renderer.
    Overlay,
    Dock,
    Glass,
    Discord,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionLog {
    pub running: bool,
    pub consecutive_crashes: u32,
    pub history: Vec<SessionRecord>,
    /// Modules running right now (persisted on every change).
    pub active_modules: BTreeSet<Module>,
    /// Consecutive crashes each module was active in.
    pub module_crashes: BTreeMap<Module, u32>,
    /// Modules kept off until the user re-enables them.
    pub quarantined: BTreeSet<Module>,
}

/// What the app should know about the previous run when it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupVerdict {
    pub crashed_last_time: bool,
    pub consecutive_crashes: u32,
    pub safe_mode: bool,
    /// Modules quarantined by this start.
    pub newly_quarantined: Vec<Module>,
    /// All quarantined modules (including earlier ones).
    pub quarantined: Vec<Module>,
}

impl SessionLog {
    /// Registers a new launch and judges the previous one.
    pub fn start(&mut self, now: u64) -> StartupVerdict {
        let crashed = self.running;
        let mut newly_quarantined = Vec::new();
        let suspects = std::mem::take(&mut self.active_modules);
        if crashed {
            self.consecutive_crashes += 1;
            if let Some(last) = self.history.last_mut() {
                last.clean = Some(false);
            }
            for module in &suspects {
                let count = self.module_crashes.entry(*module).or_default();
                *count += 1;
                if *count >= SAFE_MODE_AFTER && self.quarantined.insert(*module) {
                    newly_quarantined.push(*module);
                }
            }
            // A module that was not active in this crash is no longer a suspect.
            self.module_crashes.retain(|m, _| suspects.contains(m));
        } else {
            self.consecutive_crashes = 0;
            self.module_crashes.clear();
        }
        self.running = true;
        self.history.push(SessionRecord {
            started: now,
            ended: None,
            clean: None,
        });
        if self.history.len() > HISTORY_LEN {
            let excess = self.history.len() - HISTORY_LEN;
            self.history.drain(..excess);
        }
        // Safe mode only when the crashes cannot be pinned on a module.
        let safe_mode = self.consecutive_crashes >= SAFE_MODE_AFTER
            && suspects.is_empty()
            && newly_quarantined.is_empty();
        StartupVerdict {
            crashed_last_time: crashed,
            consecutive_crashes: self.consecutive_crashes,
            safe_mode,
            newly_quarantined,
            quarantined: self.quarantined.iter().copied().collect(),
        }
    }

    /// Records whether a module is running. Returns true when it changed
    /// (the caller then persists the log).
    pub fn set_active(&mut self, module: Module, active: bool) -> bool {
        if active {
            self.active_modules.insert(module)
        } else {
            self.active_modules.remove(&module)
        }
    }

    pub fn is_quarantined(&self, module: Module) -> bool {
        self.quarantined.contains(&module)
    }

    /// The user turned the module back on.
    pub fn release(&mut self, module: Module) -> bool {
        self.module_crashes.remove(&module);
        self.quarantined.remove(&module)
    }

    /// Marks the current run as ended cleanly.
    pub fn clean_exit(&mut self, now: u64) {
        self.running = false;
        self.consecutive_crashes = 0;
        self.active_modules.clear();
        self.module_crashes.clear();
        if let Some(last) = self.history.last_mut() {
            last.ended = Some(now);
            last.clean = Some(true);
        }
    }
}

/// `session.json` in the app data folder.
#[derive(Debug, Clone)]
pub struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    pub fn new(data_dir: impl AsRef<Path>) -> Self {
        Self {
            path: data_dir.as_ref().join("session.json"),
        }
    }

    /// Missing or unreadable → empty log (losing launch history is harmless).
    pub fn load(&self) -> SessionLog {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, log: &SessionLog) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(serde_json::to_string_pretty(log)?.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_launch_is_clean() {
        let mut log = SessionLog::default();
        let v = log.start(100);
        assert!(!v.crashed_last_time && !v.safe_mode);
        assert!(log.running);
    }

    #[test]
    fn clean_exit_then_start_is_not_a_crash() {
        let mut log = SessionLog::default();
        log.start(100);
        log.clean_exit(200);
        let v = log.start(300);
        assert!(!v.crashed_last_time);
        assert_eq!(log.history[0].clean, Some(true));
        assert_eq!(log.history[0].ended, Some(200));
    }

    #[test]
    fn one_crash_warns_two_crashes_enter_safe_mode() {
        let mut log = SessionLog::default();
        log.start(1);
        let v = log.start(2);
        assert!(v.crashed_last_time);
        assert_eq!(v.consecutive_crashes, 1);
        assert!(!v.safe_mode);
        let v = log.start(3);
        assert_eq!(v.consecutive_crashes, 2);
        assert!(v.safe_mode);
        assert_eq!(log.history[0].clean, Some(false));
    }

    #[test]
    fn clean_exit_resets_the_crash_streak() {
        let mut log = SessionLog::default();
        log.start(1);
        log.start(2);
        log.clean_exit(3);
        let v = log.start(4);
        assert_eq!(v.consecutive_crashes, 0);
        assert!(!v.safe_mode);
    }

    #[test]
    fn module_active_in_two_crashes_is_quarantined_instead_of_safe_mode() {
        let mut log = SessionLog::default();
        log.start(1);
        assert!(log.set_active(Module::Overlay, true));
        assert!(!log.set_active(Module::Overlay, true), "no change");
        let v = log.start(2); // crash 1 with the overlay on
        assert!(v.newly_quarantined.is_empty());
        log.set_active(Module::Overlay, true);
        let v = log.start(3); // crash 2 with the overlay on
        assert_eq!(v.newly_quarantined, vec![Module::Overlay]);
        assert_eq!(v.quarantined, vec![Module::Overlay]);
        assert!(!v.safe_mode, "the culprit is known: no global safe mode");
        assert!(log.is_quarantined(Module::Overlay));
    }

    #[test]
    fn quarantine_survives_clean_restarts_until_released() {
        let mut log = SessionLog::default();
        for t in 0..3 {
            log.start(t);
            log.set_active(Module::Dock, true);
        }
        log.start(10);
        log.clean_exit(11);
        let v = log.start(12);
        assert_eq!(v.quarantined, vec![Module::Dock]);
        assert!(log.release(Module::Dock));
        assert!(!log.is_quarantined(Module::Dock));
    }

    #[test]
    fn module_not_active_in_the_second_crash_is_cleared() {
        let mut log = SessionLog::default();
        log.start(1);
        log.set_active(Module::Glass, true);
        log.start(2); // crash with glass on
        let v = log.start(3); // crash with nothing active
        assert!(v.newly_quarantined.is_empty());
        assert!(v.safe_mode, "two crashes without a suspect");
        assert!(log.module_crashes.is_empty());
    }

    #[test]
    fn active_modules_reset_at_start_and_clean_exit() {
        let mut log = SessionLog::default();
        log.start(1);
        log.set_active(Module::Discord, true);
        log.clean_exit(2);
        assert!(log.active_modules.is_empty());
        log.start(3);
        assert!(log.active_modules.is_empty());
    }

    #[test]
    fn module_names_are_stable_in_json() {
        let mut log = SessionLog::default();
        log.start(1);
        log.set_active(Module::Overlay, true);
        let json = serde_json::to_string(&log).unwrap();
        assert!(json.contains(r#""activeModules":["overlay"]"#), "{json}");
    }

    #[test]
    fn history_is_bounded() {
        let mut log = SessionLog::default();
        for t in 0..25 {
            log.start(t);
            log.clean_exit(t);
        }
        assert_eq!(log.history.len(), HISTORY_LEN);
        assert_eq!(log.history.last().unwrap().started, 24);
    }

    #[test]
    fn store_roundtrip_and_garbage() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::new(dir.path());
        assert_eq!(store.load(), SessionLog::default());
        let mut log = SessionLog::default();
        log.start(5);
        store.save(&log).unwrap();
        assert_eq!(store.load(), log);
        std::fs::write(dir.path().join("session.json"), "garbage").unwrap();
        assert_eq!(store.load(), SessionLog::default());
    }
}

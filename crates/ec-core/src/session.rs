//! Launch history and crash detection.
//!
//! A "running" flag is persisted at start and cleared on a clean exit (quit,
//! sign-out, shutdown). Finding it still set on the next start means the
//! previous run ended unexpectedly. Two such runs in a row start in safe mode.

use serde::{Deserialize, Serialize};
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionLog {
    pub running: bool,
    pub consecutive_crashes: u32,
    pub history: Vec<SessionRecord>,
}

/// What the app should know about the previous run when it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupVerdict {
    pub crashed_last_time: bool,
    pub consecutive_crashes: u32,
    pub safe_mode: bool,
}

impl SessionLog {
    /// Registers a new launch and judges the previous one.
    pub fn start(&mut self, now: u64) -> StartupVerdict {
        let crashed = self.running;
        if crashed {
            self.consecutive_crashes += 1;
            if let Some(last) = self.history.last_mut() {
                last.clean = Some(false);
            }
        } else {
            self.consecutive_crashes = 0;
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
        StartupVerdict {
            crashed_last_time: crashed,
            consecutive_crashes: self.consecutive_crashes,
            safe_mode: self.consecutive_crashes >= SAFE_MODE_AFTER,
        }
    }

    /// Marks the current run as ended cleanly.
    pub fn clean_exit(&mut self, now: u64) {
        self.running = false;
        self.consecutive_crashes = 0;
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

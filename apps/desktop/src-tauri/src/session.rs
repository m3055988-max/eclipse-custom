//! Launch tracking, crash detection and safe mode (ADR-0043).

use ec_core::session::{SessionLog, SessionStore, StartupVerdict};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Session {
    store: SessionStore,
    log: Mutex<SessionLog>,
    verdict: StartupVerdict,
    safe_mode: AtomicBool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Session {
    /// Registers this launch; persists the "running" flag immediately.
    pub fn start(store: SessionStore) -> Self {
        let mut log = store.load();
        let verdict = log.start(now());
        if let Err(e) = store.save(&log) {
            log::warn!("could not save session log: {e}");
        }
        if verdict.crashed_last_time {
            log::warn!(
                "previous run ended unexpectedly ({} in a row){}",
                verdict.consecutive_crashes,
                if verdict.safe_mode {
                    ", starting in safe mode"
                } else {
                    ""
                }
            );
        }
        Self {
            store,
            log: Mutex::new(log),
            verdict,
            safe_mode: AtomicBool::new(verdict.safe_mode),
        }
    }

    pub fn verdict(&self) -> StartupVerdict {
        StartupVerdict {
            safe_mode: self.safe_mode(),
            ..self.verdict
        }
    }

    pub fn safe_mode(&self) -> bool {
        self.safe_mode.load(Ordering::Relaxed)
    }

    pub fn leave_safe_mode(&self) {
        self.safe_mode.store(false, Ordering::Relaxed);
        log::info!("safe mode turned off by the user");
    }

    /// Records a clean end (quit, sign-out, shutdown). Idempotent.
    pub fn clean_exit(&self) {
        let mut log = self.log.lock().unwrap_or_else(|e| e.into_inner());
        if !log.running {
            return;
        }
        log.clean_exit(now());
        if let Err(e) = self.store.save(&log) {
            log::warn!("could not save session log: {e}");
        }
    }

    /// Launch history as JSON for diagnostics.
    pub fn history_json(&self) -> String {
        let log = self.log.lock().unwrap_or_else(|e| e.into_inner());
        serde_json::to_string_pretty(&*log).unwrap_or_default()
    }
}

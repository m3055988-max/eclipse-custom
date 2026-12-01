//! Launch tracking, crash detection, module quarantine and safe mode
//! (ADR-0043, ADR-0052).

use ec_core::session::{Module, SessionLog, SessionStore, StartupVerdict};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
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
        for module in &verdict.newly_quarantined {
            log::warn!("module {module:?} was active in repeated crashes: quarantined");
        }
        let safe_mode = AtomicBool::new(verdict.safe_mode);
        Self {
            store,
            log: Mutex::new(log),
            verdict,
            safe_mode,
        }
    }

    fn log(&self) -> MutexGuard<'_, SessionLog> {
        self.log.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, log: &SessionLog) {
        if let Err(e) = self.store.save(log) {
            log::warn!("could not save session log: {e}");
        }
    }

    /// The startup verdict with the current safe-mode and quarantine state.
    pub fn verdict(&self) -> StartupVerdict {
        StartupVerdict {
            safe_mode: self.safe_mode(),
            quarantined: self.log().quarantined.iter().copied().collect(),
            ..self.verdict.clone()
        }
    }

    pub fn safe_mode(&self) -> bool {
        self.safe_mode.load(Ordering::Relaxed)
    }

    pub fn leave_safe_mode(&self) {
        self.safe_mode.store(false, Ordering::Relaxed);
        log::info!("safe mode turned off by the user");
    }

    pub fn is_quarantined(&self, module: Module) -> bool {
        self.log().is_quarantined(module)
    }

    /// Persists whether a module runs, so a crash can be attributed to it.
    pub fn set_module_active(&self, module: Module, active: bool) {
        let mut log = self.log();
        if log.set_active(module, active) {
            self.save(&log);
        }
    }

    /// The user turned a quarantined module back on.
    pub fn release(&self, module: Module) {
        let mut log = self.log();
        if log.release(module) {
            log::info!("module {module:?} released from quarantine by the user");
            self.save(&log);
        }
    }

    /// Records a clean end (quit, sign-out, shutdown). Idempotent.
    pub fn clean_exit(&self) {
        let mut log = self.log();
        if !log.running {
            return;
        }
        log.clean_exit(now());
        self.save(&log);
    }

    /// Launch history as JSON for diagnostics.
    pub fn history_json(&self) -> String {
        serde_json::to_string_pretty(&*self.log()).unwrap_or_default()
    }
}

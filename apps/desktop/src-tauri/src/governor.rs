//! Glue between the system watcher, the settings and `ec_core::governor`.

use crate::state::AppState;
use crate::tray;
use ec_core::governor::{evaluate, Debouncer, RunState, SystemSignals, RESUME_DELAY};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub const STATUS_EVENT: &str = "governor-status";

/// What the UI (and later the overlay engine) needs to know.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GovernorStatus {
    pub run: RunState,
    pub fps: u32,
    pub density_percent: u32,
    pub hotkey_active: bool,
}

pub struct Governor {
    inner: Mutex<Inner>,
}

struct Inner {
    signals: SystemSignals,
    debouncer: Debouncer,
    hotkey_active: bool,
    last: Option<GovernorStatus>,
}

impl Governor {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                signals: SystemSignals::default(),
                debouncer: Debouncer::new(RESUME_DELAY),
                hotkey_active: false,
                last: None,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> Option<GovernorStatus> {
        self.lock().last.clone()
    }

    /// A fullscreen window (game, video) is in the foreground right now.
    pub fn fullscreen_in_front(&self) -> bool {
        self.lock().signals.foreground_fullscreen
    }
}

/// Called by the watcher thread with every snapshot.
pub fn on_signals<R: Runtime>(app: &AppHandle<R>, signals: SystemSignals) {
    app.state::<Governor>().lock().signals = signals;
    recompute(app, false);
}

pub fn set_hotkey_active<R: Runtime>(app: &AppHandle<R>, active: bool) {
    app.state::<Governor>().lock().hotkey_active = active;
    recompute(app, false);
}

/// Re-evaluates the run state and emits it if it changed.
/// `resume_now` skips the resume delay (explicit user action).
pub fn recompute<R: Runtime>(app: &AppHandle<R>, resume_now: bool) {
    // Lock order: settings first (released here), then governor.
    let settings = app.state::<AppState>().snapshot();
    let mut rules = settings.pause_rules();
    rules.safe_mode = app.state::<crate::session::Session>().safe_mode();

    let status = {
        let governor = app.state::<Governor>();
        let mut inner = governor.lock();
        let desired = evaluate(&inner.signals, &rules);
        if resume_now && desired.is_running() {
            inner.debouncer.force(RunState::Running);
        }
        let run = inner.debouncer.update(desired, Instant::now()).clone();
        let status = GovernorStatus {
            run,
            fps: settings.load_level.fps(),
            density_percent: settings.load_level.density_percent(),
            hotkey_active: inner.hotkey_active,
        };
        if inner.last.as_ref() == Some(&status) {
            return;
        }
        inner.last = Some(status.clone());
        status
    };
    log::info!("effects: {:?}", status.run);
    let _ = app.emit(STATUS_EVENT, &status);
    crate::overlay::sync(app);
    crate::discord::sync(app);
    crate::dock::sync(app);
}

/// Toggles or sets the user's manual pause, persists it and updates tray + UI.
pub fn set_effects_paused<R: Runtime>(app: &AppHandle<R>, paused: bool) {
    let state = app.state::<AppState>();
    let (snapshot, lang) = {
        let mut s = state.settings();
        s.effects_paused = paused;
        (s.clone(), s.language)
    };
    if let Err(e) = state.store.save(&snapshot) {
        log::warn!("failed to save settings: {e}");
    }
    tray::refresh_menu(app, lang, paused);
    recompute(app, !paused);
}

pub fn toggle_effects_paused<R: Runtime>(app: &AppHandle<R>) {
    let paused = app.state::<AppState>().settings().effects_paused;
    set_effects_paused(app, !paused);
}

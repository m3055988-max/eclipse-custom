//! Performance governor: decides whether effects run and how heavy they may be.
//!
//! Everything here is pure logic over plain data so it can be unit-tested
//! without Windows. The Win32 side (`ec-win`) only collects [`SystemSignals`].

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How long the "run" condition must hold before paused effects resume.
/// Prevents flicker while Alt+Tabbing in and out of a game.
pub const RESUME_DELAY: Duration = Duration::from_secs(2);

/// The "Load: min ↔ max" slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoadLevel {
    Minimum,
    Low,
    #[default]
    Medium,
    High,
    Maximum,
}

impl LoadLevel {
    /// Frame-rate cap for every overlay effect.
    pub fn fps(self) -> u32 {
        match self {
            Self::Minimum => 15,
            Self::Low => 24,
            Self::Medium => 30,
            Self::High => 45,
            Self::Maximum => 60,
        }
    }

    /// Particle density multiplier in percent of an effect's base density.
    pub fn density_percent(self) -> u32 {
        match self {
            Self::Minimum => 25,
            Self::Low => 50,
            Self::Medium => 75,
            Self::High | Self::Maximum => 100,
        }
    }
}

/// Raw observations about the system, collected by the platform layer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemSignals {
    /// Executable name of the foreground window's process, e.g. `game.exe`.
    pub foreground_process: Option<String>,
    /// The foreground window covers its whole monitor (game, F11 video, slideshow).
    pub foreground_fullscreen: bool,
    pub session_locked: bool,
    pub display_off: bool,
    pub battery_saver: bool,
}

/// User-configurable pause rules (mirrors the relevant settings fields).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PauseRules {
    pub manual_pause: bool,
    /// Started in safe mode after repeated crashes; cleared by the user.
    pub safe_mode: bool,
    pub pause_on_fullscreen: bool,
    pub pause_on_battery_saver: bool,
    /// Fullscreen windows of these processes never pause effects.
    pub never_pause_apps: Vec<String>,
    /// These processes pause effects whenever they are in the foreground.
    pub always_pause_apps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PauseReason {
    Manual,
    SafeMode,
    SessionLocked,
    DisplayOff,
    Fullscreen { process: Option<String> },
    App { process: String },
    BatterySaver,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum RunState {
    Running,
    Paused { reason: PauseReason },
}

impl RunState {
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }
}

/// Normalizes a process name for comparison: trims, lowercases, drops any path.
pub fn normalize_process_name(name: &str) -> String {
    let trimmed = name.trim();
    let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    file.to_lowercase()
}

/// Whether `name` is a usable entry for an exception list (`something.exe`).
pub fn is_valid_process_name(name: &str) -> bool {
    let n = name.trim();
    n.len() > 4
        && n.len() <= 260
        && n.to_lowercase().ends_with(".exe")
        && !n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
}

fn list_contains(list: &[String], process: &str) -> bool {
    let p = normalize_process_name(process);
    list.iter().any(|entry| normalize_process_name(entry) == p)
}

/// Decides the desired state right now. Reasons are checked in priority order,
/// so the UI always shows the most relevant one.
pub fn evaluate(signals: &SystemSignals, rules: &PauseRules) -> RunState {
    let paused = |reason| RunState::Paused { reason };
    let process = signals.foreground_process.as_deref();

    if rules.manual_pause {
        return paused(PauseReason::Manual);
    }
    if rules.safe_mode {
        return paused(PauseReason::SafeMode);
    }
    if signals.session_locked {
        return paused(PauseReason::SessionLocked);
    }
    if signals.display_off {
        return paused(PauseReason::DisplayOff);
    }
    if let Some(p) = process {
        if list_contains(&rules.always_pause_apps, p) {
            return paused(PauseReason::App {
                process: normalize_process_name(p),
            });
        }
    }
    if rules.pause_on_fullscreen && signals.foreground_fullscreen {
        let exempt = process.is_some_and(|p| list_contains(&rules.never_pause_apps, p));
        if !exempt {
            return paused(PauseReason::Fullscreen {
                process: process.map(normalize_process_name),
            });
        }
    }
    if rules.pause_on_battery_saver && signals.battery_saver {
        return paused(PauseReason::BatterySaver);
    }
    RunState::Running
}

/// Applies [`RESUME_DELAY`]: pausing is immediate, resuming waits until the
/// "running" condition has held continuously for the delay.
#[derive(Debug)]
pub struct Debouncer {
    current: RunState,
    running_since: Option<Instant>,
    delay: Duration,
}

impl Debouncer {
    pub fn new(delay: Duration) -> Self {
        Self {
            current: RunState::Running,
            running_since: None,
            delay,
        }
    }

    pub fn current(&self) -> &RunState {
        &self.current
    }

    /// Feeds the desired state at `now`; returns the effective state.
    pub fn update(&mut self, desired: RunState, now: Instant) -> &RunState {
        match desired {
            RunState::Paused { .. } => {
                self.running_since = None;
                self.current = desired;
            }
            RunState::Running if self.current.is_running() => {}
            RunState::Running => {
                let since = *self.running_since.get_or_insert(now);
                if now.duration_since(since) >= self.delay {
                    self.current = RunState::Running;
                    self.running_since = None;
                }
            }
        }
        &self.current
    }

    /// Resumes immediately (used when the user explicitly un-pauses).
    pub fn force(&mut self, state: RunState) {
        self.current = state;
        self.running_since = None;
    }
}

/// Axis-aligned rectangle in physical pixels (`right`/`bottom` exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Whether a window counts as fullscreen on its monitor.
///
/// A window that covers the whole monitor is fullscreen, except a normal
/// maximized window with a title bar: with an auto-hidden taskbar those also
/// cover the monitor, but they are regular apps, not games or videos.
pub fn is_fullscreen(window: Rect, monitor: Rect, maximized_with_caption: bool) -> bool {
    let covers = window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom;
    covers && !maximized_with_caption
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> PauseRules {
        PauseRules {
            pause_on_fullscreen: true,
            pause_on_battery_saver: true,
            ..PauseRules::default()
        }
    }

    fn fullscreen(process: &str) -> SystemSignals {
        SystemSignals {
            foreground_process: Some(process.into()),
            foreground_fullscreen: true,
            ..SystemSignals::default()
        }
    }

    fn reason(state: RunState) -> PauseReason {
        match state {
            RunState::Paused { reason } => reason,
            RunState::Running => panic!("expected paused"),
        }
    }

    #[test]
    fn idle_desktop_runs() {
        assert_eq!(
            evaluate(&SystemSignals::default(), &rules()),
            RunState::Running
        );
    }

    #[test]
    fn fullscreen_app_pauses_with_its_name() {
        assert_eq!(
            reason(evaluate(&fullscreen("C:\\Games\\Game.EXE"), &rules())),
            PauseReason::Fullscreen {
                process: Some("game.exe".into())
            }
        );
    }

    #[test]
    fn fullscreen_ignored_when_rule_disabled() {
        let r = PauseRules {
            pause_on_fullscreen: false,
            ..rules()
        };
        assert!(evaluate(&fullscreen("game.exe"), &r).is_running());
    }

    #[test]
    fn never_pause_list_exempts_fullscreen_case_insensitively() {
        let r = PauseRules {
            never_pause_apps: vec!["Chrome.exe".into()],
            ..rules()
        };
        assert!(evaluate(&fullscreen("chrome.exe"), &r).is_running());
        assert!(!evaluate(&fullscreen("game.exe"), &r).is_running());
    }

    #[test]
    fn always_pause_list_pauses_even_windowed() {
        let r = PauseRules {
            always_pause_apps: vec!["obs64.exe".into()],
            ..rules()
        };
        let s = SystemSignals {
            foreground_process: Some("OBS64.exe".into()),
            ..SystemSignals::default()
        };
        assert_eq!(
            reason(evaluate(&s, &r)),
            PauseReason::App {
                process: "obs64.exe".into()
            }
        );
    }

    #[test]
    fn battery_saver_respects_rule() {
        let s = SystemSignals {
            battery_saver: true,
            ..SystemSignals::default()
        };
        assert_eq!(reason(evaluate(&s, &rules())), PauseReason::BatterySaver);
        let off = PauseRules {
            pause_on_battery_saver: false,
            ..rules()
        };
        assert!(evaluate(&s, &off).is_running());
    }

    #[test]
    fn reasons_follow_priority_order() {
        let all = SystemSignals {
            foreground_process: Some("game.exe".into()),
            foreground_fullscreen: true,
            session_locked: true,
            display_off: true,
            battery_saver: true,
        };
        let manual = PauseRules {
            manual_pause: true,
            ..rules()
        };
        assert_eq!(reason(evaluate(&all, &manual)), PauseReason::Manual);
        assert_eq!(reason(evaluate(&all, &rules())), PauseReason::SessionLocked);
        let unlocked = SystemSignals {
            session_locked: false,
            ..all.clone()
        };
        assert_eq!(
            reason(evaluate(&unlocked, &rules())),
            PauseReason::DisplayOff
        );
        let screen_on = SystemSignals {
            display_off: false,
            ..unlocked
        };
        assert!(matches!(
            reason(evaluate(&screen_on, &rules())),
            PauseReason::Fullscreen { .. }
        ));
    }

    #[test]
    fn safe_mode_pauses_after_manual() {
        let r = PauseRules {
            safe_mode: true,
            ..rules()
        };
        assert_eq!(
            reason(evaluate(&fullscreen("game.exe"), &r)),
            PauseReason::SafeMode
        );
        let both = PauseRules {
            manual_pause: true,
            ..r
        };
        assert_eq!(
            reason(evaluate(&SystemSignals::default(), &both)),
            PauseReason::Manual
        );
    }

    #[test]
    fn locked_session_pauses_even_without_rules() {
        let s = SystemSignals {
            session_locked: true,
            ..SystemSignals::default()
        };
        assert!(!evaluate(&s, &PauseRules::default()).is_running());
    }

    #[test]
    fn debouncer_pauses_immediately_and_resumes_after_delay() {
        let t0 = Instant::now();
        let paused = RunState::Paused {
            reason: PauseReason::Manual,
        };
        let mut d = Debouncer::new(RESUME_DELAY);
        assert_eq!(d.update(paused.clone(), t0), &paused);
        assert_eq!(d.update(RunState::Running, t0), &paused);
        assert_eq!(
            d.update(RunState::Running, t0 + Duration::from_millis(1999)),
            &paused
        );
        assert_eq!(
            d.update(RunState::Running, t0 + Duration::from_secs(2)),
            &RunState::Running
        );
    }

    #[test]
    fn debouncer_restarts_delay_when_pause_returns() {
        let t0 = Instant::now();
        let paused = RunState::Paused {
            reason: PauseReason::BatterySaver,
        };
        let mut d = Debouncer::new(RESUME_DELAY);
        d.update(paused.clone(), t0);
        d.update(RunState::Running, t0 + Duration::from_secs(1));
        d.update(paused.clone(), t0 + Duration::from_millis(1500));
        // Only 1.5 s of "running" since the last pause: still paused.
        assert_eq!(
            d.update(RunState::Running, t0 + Duration::from_secs(3)),
            &paused
        );
        assert_eq!(
            d.update(RunState::Running, t0 + Duration::from_secs(5)),
            &RunState::Running
        );
    }

    #[test]
    fn debouncer_force_skips_delay() {
        let mut d = Debouncer::new(RESUME_DELAY);
        d.update(
            RunState::Paused {
                reason: PauseReason::Manual,
            },
            Instant::now(),
        );
        d.force(RunState::Running);
        assert!(d.current().is_running());
    }

    #[test]
    fn load_levels_map_to_fps_and_density() {
        assert_eq!(
            (
                LoadLevel::Minimum.fps(),
                LoadLevel::Minimum.density_percent()
            ),
            (15, 25)
        );
        assert_eq!(
            (LoadLevel::Medium.fps(), LoadLevel::Medium.density_percent()),
            (30, 75)
        );
        assert_eq!(
            (
                LoadLevel::Maximum.fps(),
                LoadLevel::Maximum.density_percent()
            ),
            (60, 100)
        );
        assert_eq!(LoadLevel::default(), LoadLevel::Medium);
    }

    #[test]
    fn process_name_validation() {
        assert!(is_valid_process_name("game.exe"));
        assert!(is_valid_process_name("  Game.EXE "));
        assert!(!is_valid_process_name(".exe"));
        assert!(!is_valid_process_name("game"));
        assert!(!is_valid_process_name("C:\\games\\game.exe"));
        assert!(!is_valid_process_name("ga*me.exe"));
    }

    const MONITOR: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    #[test]
    fn window_covering_monitor_is_fullscreen() {
        assert!(is_fullscreen(MONITOR, MONITOR, false));
    }

    #[test]
    fn oversized_borderless_window_is_fullscreen() {
        let w = Rect {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1088,
        };
        assert!(is_fullscreen(w, MONITOR, false));
    }

    #[test]
    fn maximized_window_with_title_bar_is_not_fullscreen() {
        let w = Rect {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1088,
        };
        assert!(!is_fullscreen(w, MONITOR, true));
    }

    #[test]
    fn window_leaving_taskbar_visible_is_not_fullscreen() {
        let w = Rect {
            bottom: 1032,
            ..MONITOR
        };
        assert!(!is_fullscreen(w, MONITOR, false));
    }

    #[test]
    fn fullscreen_on_second_monitor() {
        let second = Rect {
            left: 1920,
            top: 0,
            right: 4480,
            bottom: 1440,
        };
        assert!(is_fullscreen(second, second, false));
        assert!(!is_fullscreen(MONITOR, second, false));
    }
}

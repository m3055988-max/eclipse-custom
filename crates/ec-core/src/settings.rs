//! Persistent user settings.
//!
//! Settings live in a single JSON file. Loading is forgiving: unknown fields are
//! ignored, invalid fields fall back to their defaults one by one, and a file
//! that is not valid JSON at all is moved aside (never deleted) before defaults
//! are used. Saving is atomic: write to a temp file, flush, then rename.

use crate::cursors::is_valid_set_id;
use crate::governor::{is_valid_process_name, normalize_process_name, LoadLevel, PauseRules};
use crate::seasons::{Season, SeasonChoice};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Current settings schema version. Bump it together with a step in [`migrate`].
pub const SCHEMA_VERSION: u32 = 1;

const FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Ru,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReducedMotion {
    /// Follow the Windows "Animation effects" setting.
    #[default]
    System,
    On,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub schema_version: u32,
    pub language: Language,
    /// Closing the main window hides the app to the tray instead of exiting.
    pub close_to_tray: bool,
    /// Mirrors the HKCU Run entry; the registry is the source of truth.
    pub autostart: bool,
    pub reduced_motion: ReducedMotion,
    /// The one-time "still running in the tray" notice was already shown.
    pub tray_hint_shown: bool,

    // Performance governor (slice 2). Added fields default via `serde(default)`,
    // so no schema bump is needed.
    pub load_level: LoadLevel,
    /// Effects paused by the user; survives restarts.
    pub effects_paused: bool,
    pub pause_on_fullscreen: bool,
    pub pause_on_battery_saver: bool,
    /// Fullscreen windows of these processes never pause effects.
    pub never_pause_apps: Vec<String>,
    /// These processes pause effects whenever they are in the foreground.
    pub always_pause_apps: Vec<String>,
    /// Global Ctrl+Alt+E toggles the manual pause.
    pub pause_hotkey_enabled: bool,
    /// GPU acceleration for the settings window's WebView2. Off by default:
    /// saves ~77 MB while the window is open (see docs/PERF.md). Overlays are
    /// rendered natively and are not affected.
    pub ui_hardware_acceleration: bool,

    // Seasonal effects (slice 3).
    pub effects_enabled: bool,
    pub season_choice: SeasonChoice,
    /// Percent of the natural amount, 10–200.
    pub effect_density: u32,
    /// Percent of the natural speed, 25–200.
    pub effect_speed: u32,
    /// −100 (left) … 100 (right).
    pub effect_wind: i32,
    /// Percent of the natural size, 50–200.
    pub effect_size: u32,
    pub snow_accumulation: bool,
    /// Render effects on the CPU (WARP) instead of the GPU.
    pub effects_software_rendering: bool,

    // Cursors (slice 4).
    /// Applied cursor set id; `None` = Windows scheme untouched or restored.
    /// Owned by the backend (changed only by applying or restoring).
    pub cursor_set: Option<String>,
    /// Pointer size step 1–15 as in Windows settings (32 px + 16 px per step).
    /// Owned by the backend; mirrors the registry.
    pub cursor_size: u32,
    pub cursor_trail: TrailStyle,
    /// Switch the cursor set when the season changes.
    pub seasonal_cursors: bool,
    pub season_cursor_sets: SeasonCursorSets,
}

/// Cursor trail styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrailStyle {
    #[default]
    None,
    Season,
    Sparks,
    Rainbow,
    Stars,
}

/// Cursor set id per season for seasonal switching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeasonCursorSets {
    pub winter: String,
    pub spring: String,
    pub summer: String,
    pub autumn: String,
}

impl Default for SeasonCursorSets {
    fn default() -> Self {
        Self {
            winter: "snow".into(),
            spring: "glass".into(),
            summer: "eclipse".into(),
            autumn: "eclipse".into(),
        }
    }
}

impl SeasonCursorSets {
    pub fn for_season(&self, season: Season) -> &str {
        match season {
            Season::Winter => &self.winter,
            Season::Spring => &self.spring,
            Season::Summer => &self.summer,
            Season::Autumn => &self.autumn,
        }
    }
}

pub const CURSOR_SIZE_RANGE: (u32, u32) = (1, 15);

/// Windows `CursorBaseSize` in pixels for a size step (1 → 32, 15 → 256).
pub fn cursor_base_size(step: u32) -> u32 {
    32 + (step.clamp(CURSOR_SIZE_RANGE.0, CURSOR_SIZE_RANGE.1) - 1) * 16
}

/// Size step for a `CursorBaseSize` in pixels (nearest step).
pub fn cursor_size_step(base_size: u32) -> u32 {
    ((base_size.saturating_sub(32) + 8) / 16 + 1).clamp(CURSOR_SIZE_RANGE.0, CURSOR_SIZE_RANGE.1)
}

pub const EFFECT_DENSITY_RANGE: (u32, u32) = (10, 200);
pub const EFFECT_SPEED_RANGE: (u32, u32) = (25, 200);
pub const EFFECT_WIND_RANGE: (i32, i32) = (-100, 100);
pub const EFFECT_SIZE_RANGE: (u32, u32) = (50, 200);

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            language: Language::Ru,
            close_to_tray: true,
            autostart: false,
            reduced_motion: ReducedMotion::System,
            tray_hint_shown: false,
            load_level: LoadLevel::Medium,
            effects_paused: false,
            pause_on_fullscreen: true,
            pause_on_battery_saver: true,
            never_pause_apps: Vec::new(),
            always_pause_apps: Vec::new(),
            pause_hotkey_enabled: true,
            ui_hardware_acceleration: false,
            effects_enabled: true,
            season_choice: SeasonChoice::Auto,
            effect_density: 100,
            effect_speed: 100,
            effect_wind: 0,
            effect_size: 100,
            snow_accumulation: true,
            effects_software_rendering: false,
            cursor_set: None,
            cursor_size: 1,
            cursor_trail: TrailStyle::None,
            seasonal_cursors: false,
            season_cursor_sets: SeasonCursorSets::default(),
        }
    }
}

impl Settings {
    /// Pause rules for the governor derived from these settings.
    pub fn pause_rules(&self) -> PauseRules {
        PauseRules {
            manual_pause: self.effects_paused,
            safe_mode: false,
            pause_on_fullscreen: self.pause_on_fullscreen,
            pause_on_battery_saver: self.pause_on_battery_saver,
            never_pause_apps: self.never_pause_apps.clone(),
            always_pause_apps: self.always_pause_apps.clone(),
        }
    }

    /// Cleans user input: clamps effect sliders, normalizes app lists
    /// (valid entries only, no duplicates).
    pub fn sanitize(&mut self) {
        self.cursor_size = self
            .cursor_size
            .clamp(CURSOR_SIZE_RANGE.0, CURSOR_SIZE_RANGE.1);
        if self
            .cursor_set
            .as_deref()
            .is_some_and(|id| !is_valid_set_id(id))
        {
            self.cursor_set = None;
        }
        let defaults = SeasonCursorSets::default();
        for (value, fallback) in [
            (&mut self.season_cursor_sets.winter, defaults.winter),
            (&mut self.season_cursor_sets.spring, defaults.spring),
            (&mut self.season_cursor_sets.summer, defaults.summer),
            (&mut self.season_cursor_sets.autumn, defaults.autumn),
        ] {
            if !is_valid_set_id(value) {
                *value = fallback;
            }
        }
        self.effect_density = self
            .effect_density
            .clamp(EFFECT_DENSITY_RANGE.0, EFFECT_DENSITY_RANGE.1);
        self.effect_speed = self
            .effect_speed
            .clamp(EFFECT_SPEED_RANGE.0, EFFECT_SPEED_RANGE.1);
        self.effect_wind = self
            .effect_wind
            .clamp(EFFECT_WIND_RANGE.0, EFFECT_WIND_RANGE.1);
        self.effect_size = self
            .effect_size
            .clamp(EFFECT_SIZE_RANGE.0, EFFECT_SIZE_RANGE.1);
        for list in [&mut self.never_pause_apps, &mut self.always_pause_apps] {
            let mut clean: Vec<String> = Vec::new();
            for name in list.iter() {
                let n = normalize_process_name(name);
                if is_valid_process_name(&n) && !clean.contains(&n) {
                    clean.push(n);
                }
            }
            *list = clean;
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("settings file I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("settings serialization failed: {0}")]
    Json(#[from] serde_json::Error),
}

/// Result of [`SettingsStore::load`].
#[derive(Debug)]
pub struct LoadOutcome {
    pub settings: Settings,
    /// Set when the file was unreadable JSON and was moved to this path.
    pub corrupt_backup: Option<PathBuf>,
    /// Top-level keys whose values were invalid and were reset to defaults.
    pub reset_fields: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    /// Creates a store for `settings.json` inside `dir`. Nothing is touched on disk.
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            path: dir.as_ref().join(FILE_NAME),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<LoadOutcome, SettingsError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoadOutcome {
                    settings: Settings::default(),
                    corrupt_backup: None,
                    reset_fields: Vec::new(),
                })
            }
            Err(e) => return Err(e.into()),
        };

        // Editors and PowerShell 5 (`Set-Content -Encoding utf8`) prepend a
        // UTF-8 BOM, which serde_json rejects; it must not reset the settings.
        let json = text.strip_prefix('\u{feff}').unwrap_or(&text);
        match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(mut obj)) => {
                migrate(&mut obj);
                let (settings, reset_fields) = merge_with_defaults(obj);
                Ok(LoadOutcome {
                    settings,
                    corrupt_backup: None,
                    reset_fields,
                })
            }
            _ => {
                let backup = self.path.with_file_name(format!(
                    "settings.corrupt-{}.json",
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                ));
                fs::rename(&self.path, &backup)?;
                Ok(LoadOutcome {
                    settings: Settings::default(),
                    corrupt_backup: Some(backup),
                    reset_fields: Vec::new(),
                })
            }
        }
    }

    pub fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_file_name(format!("{FILE_NAME}.tmp"));
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(serde_json::to_string_pretty(settings)?.as_bytes())?;
            file.sync_all()?;
        }
        // On Windows std::fs::rename replaces the target (MOVEFILE_REPLACE_EXISTING).
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// Upgrades an older settings object in place to [`SCHEMA_VERSION`].
fn migrate(obj: &mut Map<String, Value>) {
    let version = obj
        .get("schemaVersion")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    // v0 -> v1: initial schema, no structural changes. Future steps go here:
    // if version < 2 { ... }
    if version < u64::from(SCHEMA_VERSION) {
        obj.insert("schemaVersion".into(), SCHEMA_VERSION.into());
    }
}

/// Applies each field of `file` over the defaults, skipping fields whose value
/// does not deserialize, so one bad value never resets the whole file.
fn merge_with_defaults(file: Map<String, Value>) -> (Settings, Vec<String>) {
    let mut base = match serde_json::to_value(Settings::default()) {
        Ok(Value::Object(obj)) => obj,
        _ => unreachable!("Settings always serializes to an object"),
    };
    let known: Vec<String> = base.keys().cloned().collect();
    let mut reset = Vec::new();

    for (key, value) in file {
        if !known.contains(&key) {
            continue;
        }
        let mut candidate = base.clone();
        candidate.insert(key.clone(), value);
        if serde_json::from_value::<Settings>(Value::Object(candidate.clone())).is_ok() {
            base = candidate;
        } else {
            reset.push(key);
        }
    }

    let settings =
        serde_json::from_value(Value::Object(base)).expect("merged settings are always valid");
    (settings, reset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, SettingsStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path());
        (dir, store)
    }

    #[test]
    fn missing_file_gives_defaults() {
        let (_dir, store) = store();
        let out = store.load().unwrap();
        assert_eq!(out.settings, Settings::default());
        assert!(out.corrupt_backup.is_none());
        assert!(!store.path().exists(), "load must not create the file");
    }

    #[test]
    fn save_then_load_roundtrips() {
        let (_dir, store) = store();
        let s = Settings {
            language: Language::En,
            close_to_tray: false,
            reduced_motion: ReducedMotion::On,
            tray_hint_shown: true,
            ..Settings::default()
        };
        store.save(&s).unwrap();
        assert_eq!(store.load().unwrap().settings, s);
    }

    #[test]
    fn save_creates_missing_dir_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        let store = SettingsStore::new(&nested);
        store.save(&Settings::default()).unwrap();
        let names: Vec<_> = fs::read_dir(&nested)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, vec![FILE_NAME.to_string()]);
    }

    #[test]
    fn json_uses_camel_case_and_lowercase_enums() {
        let (_dir, store) = store();
        store.save(&Settings::default()).unwrap();
        let text = fs::read_to_string(store.path()).unwrap();
        assert!(text.contains("\"closeToTray\": true"));
        assert!(text.contains("\"language\": \"ru\""));
        assert!(text.contains("\"schemaVersion\": 1"));
    }

    #[test]
    fn corrupt_file_is_moved_aside_and_defaults_used() {
        let (dir, store) = store();
        fs::write(store.path(), "{ not json").unwrap();
        let out = store.load().unwrap();
        assert_eq!(out.settings, Settings::default());
        let backup = out.corrupt_backup.expect("backup path");
        assert_eq!(fs::read_to_string(&backup).unwrap(), "{ not json");
        assert!(backup.starts_with(dir.path()));
        assert!(!store.path().exists());
    }

    #[test]
    fn utf8_bom_is_accepted() {
        let (_dir, store) = store();
        fs::write(store.path(), "\u{feff}{\"language\":\"en\"}").unwrap();
        let out = store.load().unwrap();
        assert!(out.corrupt_backup.is_none());
        assert_eq!(out.settings.language, Language::En);
    }

    #[test]
    fn non_object_json_is_treated_as_corrupt() {
        let (_dir, store) = store();
        fs::write(store.path(), "[1, 2, 3]").unwrap();
        assert!(store.load().unwrap().corrupt_backup.is_some());
    }

    #[test]
    fn invalid_field_resets_only_that_field() {
        let (_dir, store) = store();
        fs::write(
            store.path(),
            r#"{"schemaVersion":1,"language":"de","closeToTray":false,"reducedMotion":"on"}"#,
        )
        .unwrap();
        let out = store.load().unwrap();
        assert_eq!(out.settings.language, Language::Ru);
        assert!(!out.settings.close_to_tray);
        assert_eq!(out.settings.reduced_motion, ReducedMotion::On);
        assert_eq!(out.reset_fields, vec!["language".to_string()]);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let (_dir, store) = store();
        fs::write(store.path(), r#"{"language":"en","someFutureFlag":42}"#).unwrap();
        let out = store.load().unwrap();
        assert_eq!(out.settings.language, Language::En);
        assert!(out.reset_fields.is_empty());
    }

    #[test]
    fn slice1_file_gets_governor_defaults() {
        let (_dir, store) = store();
        fs::write(
            store.path(),
            r#"{"schemaVersion":1,"language":"en","closeToTray":false}"#,
        )
        .unwrap();
        let s = store.load().unwrap().settings;
        assert_eq!(s.language, Language::En);
        assert_eq!(s.load_level, LoadLevel::Medium);
        assert!(s.pause_on_fullscreen && s.pause_on_battery_saver && s.pause_hotkey_enabled);
        assert!(!s.effects_paused);
        assert!(!s.ui_hardware_acceleration);
    }

    #[test]
    fn effect_defaults_and_clamping() {
        let d = Settings::default();
        assert!(d.effects_enabled && d.snow_accumulation && !d.effects_software_rendering);
        assert_eq!(d.season_choice, SeasonChoice::Auto);
        assert_eq!(
            (
                d.effect_density,
                d.effect_speed,
                d.effect_wind,
                d.effect_size
            ),
            (100, 100, 0, 100)
        );
        let mut s = Settings {
            effect_density: 0,
            effect_speed: 1000,
            effect_wind: -500,
            effect_size: 5,
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(
            (
                s.effect_density,
                s.effect_speed,
                s.effect_wind,
                s.effect_size
            ),
            (10, 200, -100, 50)
        );
    }

    #[test]
    fn cursor_size_steps_match_windows() {
        assert_eq!(cursor_base_size(1), 32);
        assert_eq!(cursor_base_size(2), 48);
        assert_eq!(cursor_base_size(15), 256);
        assert_eq!(cursor_base_size(99), 256);
        for step in 1..=15 {
            assert_eq!(cursor_size_step(cursor_base_size(step)), step);
        }
        assert_eq!(cursor_size_step(0), 1);
        assert_eq!(cursor_size_step(40), 2);
        assert_eq!(cursor_size_step(1000), 15);
    }

    #[test]
    fn cursor_settings_defaults_and_sanitizing() {
        let d = Settings::default();
        assert_eq!(d.cursor_set, None);
        assert_eq!(d.cursor_trail, TrailStyle::None);
        assert!(!d.seasonal_cursors);
        assert_eq!(d.season_cursor_sets.for_season(Season::Winter), "snow");

        let mut s = Settings {
            cursor_size: 0,
            cursor_set: Some("../evil".into()),
            season_cursor_sets: SeasonCursorSets {
                winter: "Bad Id".into(),
                ..SeasonCursorSets::default()
            },
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.cursor_size, 1);
        assert_eq!(s.cursor_set, None);
        assert_eq!(s.season_cursor_sets.winter, "snow");
    }

    #[test]
    fn sanitize_normalizes_and_dedupes_app_lists() {
        let mut s = Settings {
            never_pause_apps: vec![
                "Chrome.exe".into(),
                "chrome.exe".into(),
                "  vlc.EXE ".into(),
                "notepad".into(),
            ],
            always_pause_apps: vec!["C:\\x\\obs64.exe".into()],
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.never_pause_apps, vec!["chrome.exe", "vlc.exe"]);
        assert_eq!(s.always_pause_apps, vec!["obs64.exe"]);
    }

    #[test]
    fn legacy_file_without_version_is_migrated() {
        let (_dir, store) = store();
        fs::write(store.path(), r#"{"language":"en"}"#).unwrap();
        let out = store.load().unwrap();
        assert_eq!(out.settings.schema_version, SCHEMA_VERSION);
        assert_eq!(out.settings.language, Language::En);
    }
}

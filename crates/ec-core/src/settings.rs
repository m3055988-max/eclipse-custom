//! Persistent user settings.
//!
//! Settings live in a single JSON file. Loading is forgiving: unknown fields are
//! ignored, invalid fields fall back to their defaults one by one, and a file
//! that is not valid JSON at all is moved aside (never deleted) before defaults
//! are used. Saving is atomic: write to a temp file, flush, then rename.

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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            language: Language::Ru,
            close_to_tray: true,
            autostart: false,
            reduced_motion: ReducedMotion::System,
            tray_hint_shown: false,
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

        match serde_json::from_str::<Value>(&text) {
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
    fn legacy_file_without_version_is_migrated() {
        let (_dir, store) = store();
        fs::write(store.path(), r#"{"language":"en"}"#).unwrap();
        let out = store.load().unwrap();
        assert_eq!(out.settings.schema_version, SCHEMA_VERSION);
        assert_eq!(out.settings.language, Language::En);
    }
}

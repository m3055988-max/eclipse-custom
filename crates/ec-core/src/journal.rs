//! State Journal: the original value of every system setting the app changes.
//!
//! Before the app first writes a registry value, the value Windows had is
//! recorded here (once: later writes keep the first record). Restoring an
//! area writes the originals back and forgets them. The journal is persisted
//! before the system is touched, so a crash can never lose an original.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// A registry value as stored in the journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RegValue {
    String { data: String },
    ExpandString { data: String },
    Dword { data: u32 },
}

/// Groups of settings restored together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Area {
    /// Cursor scheme and pointer size.
    Cursors,
    /// Taskbar auto-hide, stored as key `shell:appbar`, name `autoHide`,
    /// a DWORD 0/1 (restored through SHAppBarMessage, not the registry).
    Taskbar,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub area: Area,
    /// Key under HKEY_CURRENT_USER.
    pub key: String,
    /// Value name; empty string is the key's default value.
    pub name: String,
    /// What Windows had before the app's first change; `None` = did not exist.
    pub original: Option<RegValue>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    entries: Vec<JournalEntry>,
}

impl Journal {
    /// Records the original value unless this value is already journaled.
    /// Returns true when a new entry was added.
    pub fn record(
        &mut self,
        area: Area,
        key: &str,
        name: &str,
        original: Option<RegValue>,
    ) -> bool {
        let exists = self
            .entries
            .iter()
            .any(|e| e.key.eq_ignore_ascii_case(key) && e.name.eq_ignore_ascii_case(name));
        if exists {
            return false;
        }
        self.entries.push(JournalEntry {
            area,
            key: key.to_string(),
            name: name.to_string(),
            original,
        });
        true
    }

    pub fn entries(&self) -> &[JournalEntry] {
        &self.entries
    }

    pub fn has_area(&self, area: Area) -> bool {
        self.entries.iter().any(|e| e.area == area)
    }

    /// Entries of an area, for restoring. They stay in the journal until
    /// [`Journal::forget`] confirms the restore succeeded.
    pub fn area(&self, area: Area) -> Vec<JournalEntry> {
        self.entries
            .iter()
            .filter(|e| e.area == area)
            .cloned()
            .collect()
    }

    pub fn forget(&mut self, area: Area) {
        self.entries.retain(|e| e.area != area);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("journal file I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("journal file is not valid: {0}")]
    Json(#[from] serde_json::Error),
}

/// `backups/journal.json` in the app data folder.
#[derive(Debug, Clone)]
pub struct JournalStore {
    path: PathBuf,
}

impl JournalStore {
    pub fn new(data_dir: impl AsRef<Path>) -> Self {
        Self {
            path: data_dir.as_ref().join("backups").join("journal.json"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A missing file is an empty journal. An unreadable one is an error on
    /// purpose: silently starting empty would lose the originals.
    pub fn load(&self) -> Result<Journal, JournalError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(serde_json::from_str(text.trim_start_matches('\u{feff}'))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Journal::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, journal: &Journal) -> Result<(), JournalError> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(serde_json::to_string_pretty(journal)?.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sz(s: &str) -> Option<RegValue> {
        Some(RegValue::ExpandString { data: s.into() })
    }

    #[test]
    fn first_record_wins() {
        let mut j = Journal::default();
        assert!(j.record(
            Area::Cursors,
            r"Control Panel\Cursors",
            "Arrow",
            sz("orig.cur")
        ));
        assert!(!j.record(
            Area::Cursors,
            r"control panel\cursors",
            "arrow",
            sz("ours.cur")
        ));
        assert_eq!(j.entries().len(), 1);
        assert_eq!(j.entries()[0].original, sz("orig.cur"));
    }

    #[test]
    fn missing_values_are_recorded_as_none() {
        let mut j = Journal::default();
        j.record(Area::Cursors, "K", "Pin", None);
        assert_eq!(j.area(Area::Cursors)[0].original, None);
    }

    #[test]
    fn restore_flow_keeps_entries_until_forgotten() {
        let mut j = Journal::default();
        j.record(Area::Cursors, "K", "Arrow", sz("a"));
        j.record(Area::Cursors, "K", "Hand", None);
        assert!(j.has_area(Area::Cursors));
        assert_eq!(j.area(Area::Cursors).len(), 2);
        assert!(
            j.has_area(Area::Cursors),
            "reading an area does not clear it"
        );
        j.forget(Area::Cursors);
        assert!(!j.has_area(Area::Cursors));
        // After a restore, the next change records the (restored) original again.
        assert!(j.record(Area::Cursors, "K", "Arrow", sz("a")));
    }

    #[test]
    fn store_roundtrip_and_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = JournalStore::new(dir.path());
        assert_eq!(store.load().unwrap(), Journal::default());
        let mut j = Journal::default();
        j.record(
            Area::Cursors,
            "K",
            "",
            Some(RegValue::String {
                data: "Windows".into(),
            }),
        );
        j.record(
            Area::Cursors,
            "K2",
            "CursorSize",
            Some(RegValue::Dword { data: 1 }),
        );
        store.save(&j).unwrap();
        assert!(
            store.path().ends_with("backups/journal.json")
                || store.path().ends_with(r"backups\journal.json")
        );
        assert_eq!(store.load().unwrap(), j);
        let text = std::fs::read_to_string(store.path()).unwrap();
        assert!(text.contains("\"type\": \"dword\""));
    }

    #[test]
    fn corrupt_journal_is_an_error_not_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = JournalStore::new(dir.path());
        std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        std::fs::write(store.path(), "{ nope").unwrap();
        assert!(store.load().is_err());
    }
}

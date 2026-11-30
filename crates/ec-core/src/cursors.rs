//! Cursor sets: Windows cursor roles, the set manifest format and parsing of
//! classic `install.inf` cursor packs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The 17 cursors of a Windows scheme (`HKCU\Control Panel\Cursors`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CursorRole {
    Arrow,
    Help,
    AppStarting,
    Wait,
    Crosshair,
    IBeam,
    NWPen,
    No,
    SizeNS,
    SizeWE,
    SizeNWSE,
    SizeNESW,
    SizeAll,
    UpArrow,
    Hand,
    Pin,
    Person,
}

impl CursorRole {
    pub const ALL: [CursorRole; 17] = [
        CursorRole::Arrow,
        CursorRole::Help,
        CursorRole::AppStarting,
        CursorRole::Wait,
        CursorRole::Crosshair,
        CursorRole::IBeam,
        CursorRole::NWPen,
        CursorRole::No,
        CursorRole::SizeNS,
        CursorRole::SizeWE,
        CursorRole::SizeNWSE,
        CursorRole::SizeNESW,
        CursorRole::SizeAll,
        CursorRole::UpArrow,
        CursorRole::Hand,
        CursorRole::Pin,
        CursorRole::Person,
    ];

    /// Value name under `HKCU\Control Panel\Cursors`.
    pub fn registry_name(self) -> &'static str {
        match self {
            CursorRole::Arrow => "Arrow",
            CursorRole::Help => "Help",
            CursorRole::AppStarting => "AppStarting",
            CursorRole::Wait => "Wait",
            CursorRole::Crosshair => "Crosshair",
            CursorRole::IBeam => "IBeam",
            CursorRole::NWPen => "NWPen",
            CursorRole::No => "No",
            CursorRole::SizeNS => "SizeNS",
            CursorRole::SizeWE => "SizeWE",
            CursorRole::SizeNWSE => "SizeNWSE",
            CursorRole::SizeNESW => "SizeNESW",
            CursorRole::SizeAll => "SizeAll",
            CursorRole::UpArrow => "UpArrow",
            CursorRole::Hand => "Hand",
            CursorRole::Pin => "Pin",
            CursorRole::Person => "Person",
        }
    }

    pub fn from_registry_name(name: &str) -> Option<CursorRole> {
        CursorRole::ALL
            .into_iter()
            .find(|r| r.registry_name().eq_ignore_ascii_case(name))
    }

    /// Busy cursors are animated in the built-in sets.
    pub fn animated(self) -> bool {
        matches!(self, CursorRole::Wait | CursorRole::AppStarting)
    }

    /// Keys used for this role in the `[Strings]` section of `install.inf`
    /// files (including the historical "unavailiable" misspelling).
    fn inf_keys(self) -> &'static [&'static str] {
        match self {
            CursorRole::Arrow => &["pointer", "arrow", "normal"],
            CursorRole::Help => &["help"],
            CursorRole::AppStarting => &["work", "working", "appstarting"],
            CursorRole::Wait => &["busy", "wait"],
            CursorRole::Crosshair => &["cross", "precision", "crosshair"],
            CursorRole::IBeam => &["text", "beam", "ibeam"],
            CursorRole::NWPen => &["hand", "handwriting", "pen", "nwpen"],
            CursorRole::No => &["unavailiable", "unavailable", "unavail", "no"],
            CursorRole::SizeNS => &["vert", "sizens"],
            CursorRole::SizeWE => &["horz", "sizewe"],
            CursorRole::SizeNWSE => &["dgn1", "sizenwse"],
            CursorRole::SizeNESW => &["dgn2", "sizenesw"],
            CursorRole::SizeAll => &["move", "sizeall"],
            CursorRole::UpArrow => &["alternate", "uparrow"],
            CursorRole::Hand => &["link", "select", "hand2"],
            CursorRole::Pin => &["pin", "location"],
            CursorRole::Person => &["person"],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CursorCategory {
    Simple,
    MacLike,
    Retro,
    Pixel,
    Neon,
    Glass,
    Cute,
    Animated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizedName {
    pub ru: String,
    pub en: String,
}

/// `manifest.json` of a cursor set folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorSetManifest {
    pub id: String,
    pub version: u32,
    pub name: LocalizedName,
    pub categories: Vec<CursorCategory>,
    pub author: String,
    pub license: String,
    /// Registry role name → file name inside the set folder.
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PackError {
    #[error("invalid set id: {0}")]
    InvalidId(String),
    #[error("unknown cursor role: {0}")]
    UnknownRole(String),
    #[error("unsafe or unsupported file name: {0}")]
    BadFileName(String),
    #[error("the set has no Arrow cursor")]
    MissingArrow,
    #[error("no [Strings] entries with cursor files found")]
    EmptyInf,
}

/// Ids are lowercase slugs: they become folder names.
pub fn is_valid_set_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
}

/// A plain file name in the set folder with a cursor extension. No paths,
/// so a manifest can never point outside its folder.
pub fn is_safe_cursor_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= 128
        && !name.contains(['/', '\\', ':'])
        && name != "."
        && name != ".."
        && (lower.ends_with(".cur") || lower.ends_with(".ani"))
}

impl CursorSetManifest {
    pub fn validate(&self) -> Result<(), PackError> {
        if !is_valid_set_id(&self.id) {
            return Err(PackError::InvalidId(self.id.clone()));
        }
        for (role, file) in &self.files {
            if CursorRole::from_registry_name(role).is_none() {
                return Err(PackError::UnknownRole(role.clone()));
            }
            if !is_safe_cursor_file(file) {
                return Err(PackError::BadFileName(file.clone()));
            }
        }
        if !self.files.contains_key(CursorRole::Arrow.registry_name()) {
            return Err(PackError::MissingArrow);
        }
        Ok(())
    }

    /// File for a role, if the set provides one.
    pub fn file_for(&self, role: CursorRole) -> Option<&str> {
        self.files.get(role.registry_name()).map(String::as_str)
    }
}

/// Reads role → file name from a classic cursor pack `install.inf`.
///
/// Only the `[Strings]` section is used, the de-facto standard of packs from
/// DeviantArt and similar sites, for example `pointer = "Normal.ani"`.
pub fn parse_install_inf(text: &str) -> Result<BTreeMap<CursorRole, String>, PackError> {
    let mut in_strings = false;
    let mut result = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            in_strings = line.eq_ignore_ascii_case("[strings]");
            continue;
        }
        if !in_strings {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        // Values may be quoted and may carry a trailing comment.
        let value = value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"')
            .trim();
        // Some packs put a relative path here; only the file name matters.
        let file = value.rsplit(['\\', '/']).next().unwrap_or(value);
        if !is_safe_cursor_file(file) {
            continue;
        }
        if let Some(role) = CursorRole::ALL
            .into_iter()
            .find(|r| r.inf_keys().contains(&key.as_str()))
        {
            result.entry(role).or_insert_with(|| file.to_string());
        }
    }
    if result.is_empty() {
        return Err(PackError::EmptyInf);
    }
    if !result.contains_key(&CursorRole::Arrow) {
        return Err(PackError::MissingArrow);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> CursorSetManifest {
        CursorSetManifest {
            id: "eclipse".into(),
            version: 1,
            name: LocalizedName {
                ru: "Затмение".into(),
                en: "Eclipse".into(),
            },
            categories: vec![CursorCategory::Simple],
            author: "Eclipse Custom".into(),
            license: "GPL-3.0-or-later".into(),
            files: [("Arrow".to_string(), "arrow.cur".to_string())].into(),
        }
    }

    #[test]
    fn roles_roundtrip_through_registry_names() {
        assert_eq!(CursorRole::ALL.len(), 17);
        for role in CursorRole::ALL {
            assert_eq!(
                CursorRole::from_registry_name(role.registry_name()),
                Some(role)
            );
        }
        assert_eq!(
            CursorRole::from_registry_name("arrow"),
            Some(CursorRole::Arrow)
        );
        assert_eq!(CursorRole::from_registry_name("Nope"), None);
    }

    #[test]
    fn manifest_json_roundtrip() {
        let m = manifest();
        let json = serde_json::to_string(&m).unwrap();
        assert!(json.contains("\"categories\":[\"simple\"]"));
        assert_eq!(serde_json::from_str::<CursorSetManifest>(&json).unwrap(), m);
    }

    #[test]
    fn valid_manifest_passes() {
        assert_eq!(manifest().validate(), Ok(()));
        assert_eq!(manifest().file_for(CursorRole::Arrow), Some("arrow.cur"));
        assert_eq!(manifest().file_for(CursorRole::Hand), None);
    }

    #[test]
    fn manifest_rejects_bad_ids_roles_and_paths() {
        let mut m = manifest();
        m.id = "Bad Id".into();
        assert!(matches!(m.validate(), Err(PackError::InvalidId(_))));

        let mut m = manifest();
        m.files.insert("Wheel".into(), "w.cur".into());
        assert!(matches!(m.validate(), Err(PackError::UnknownRole(_))));

        for evil in ["..\\..\\evil.cur", "C:\\x.cur", "a/b.cur", "arrow.exe", ""] {
            let mut m = manifest();
            m.files.insert("Hand".into(), evil.into());
            assert!(
                matches!(m.validate(), Err(PackError::BadFileName(_))),
                "{evil}"
            );
        }

        let mut m = manifest();
        m.files.clear();
        assert_eq!(m.validate(), Err(PackError::MissingArrow));
    }

    #[test]
    fn set_id_rules() {
        assert!(is_valid_set_id("snow"));
        assert!(is_valid_set_id("user-1a2b"));
        assert!(!is_valid_set_id(""));
        assert!(!is_valid_set_id("-x"));
        assert!(!is_valid_set_id("Snow"));
        assert!(!is_valid_set_id("a/b"));
    }

    const INF: &str = r#"
; Typical cursor pack
[Version]
signature="$CHICAGO$"

[DefaultInstall]
CopyFiles = Scheme.Cur

[Strings]
CUR_DIR = "Cursors\Sweet"
SCHEME_NAME = "Sweet"
pointer = "Normal.ani"
help = "Help.cur" ; trailing comment
work    = "Working.ani"
busy    = "Busy.ani"
Text    = "Text.cur"
unavailiable = "Unavailable.cur"
link    = "sub\Link.cur"
vert = "Vertical.cur"
evil = "..\..\run.exe"
"#;

    #[test]
    fn parses_install_inf_strings() {
        let map = parse_install_inf(INF).unwrap();
        assert_eq!(map[&CursorRole::Arrow], "Normal.ani");
        assert_eq!(map[&CursorRole::Help], "Help.cur");
        assert_eq!(map[&CursorRole::AppStarting], "Working.ani");
        assert_eq!(map[&CursorRole::Wait], "Busy.ani");
        assert_eq!(map[&CursorRole::IBeam], "Text.cur");
        assert_eq!(map[&CursorRole::No], "Unavailable.cur");
        assert_eq!(map[&CursorRole::Hand], "Link.cur");
        assert_eq!(map[&CursorRole::SizeNS], "Vertical.cur");
        assert_eq!(map.len(), 8);
    }

    #[test]
    fn inf_without_strings_or_arrow_is_rejected() {
        assert_eq!(
            parse_install_inf("[Version]\nx=1"),
            Err(PackError::EmptyInf)
        );
        assert_eq!(
            parse_install_inf("[Strings]\nhelp=\"h.cur\""),
            Err(PackError::MissingArrow)
        );
    }

    #[test]
    fn inf_accepts_bom_and_crlf() {
        let text = "\u{feff}[Strings]\r\npointer = \"A.cur\"\r\n";
        assert_eq!(
            parse_install_inf(text).unwrap()[&CursorRole::Arrow],
            "A.cur"
        );
    }
}

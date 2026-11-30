//! Glass for app windows: settings and the "which windows" rule.

use crate::governor::normalize_process_name;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GlassKind {
    Mica,
    #[default]
    Acrylic,
    /// Mica variant used by tabbed windows (more tinted).
    Tabbed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlassSettings {
    pub enabled: bool,
    pub kind: GlassKind,
    /// Force dark title bars on those windows.
    pub dark: bool,
    /// Extend the glass into the window body (only looks right in apps that
    /// paint a transparent background).
    pub extend_frame: bool,
    /// Executable names, e.g. `explorer.exe`.
    pub apps: Vec<String>,
}

impl Default for GlassSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: GlassKind::Acrylic,
            dark: true,
            extend_frame: false,
            apps: vec!["explorer.exe".into()],
        }
    }
}

impl GlassSettings {
    pub fn sanitize(&mut self) {
        let mut seen = Vec::new();
        self.apps = self
            .apps
            .iter()
            .map(|a| normalize_process_name(a))
            .filter(|a| {
                a.ends_with(".exe") && !seen.contains(a) && {
                    seen.push(a.clone());
                    true
                }
            })
            .take(64)
            .collect();
    }
}

/// Should a top-level window of `process` with window class `class` get glass?
/// Explorer owns the desktop and taskbar too, so only its folder windows count.
pub fn wants_glass(apps: &[String], process: &str, class: &str) -> bool {
    let process = normalize_process_name(process);
    if !apps.contains(&process) {
        return false;
    }
    if process == "explorer.exe" {
        return class == "CabinetWClass";
    }
    !matches!(
        class,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "tooltips_class32"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_only_folder_windows() {
        let apps = GlassSettings::default().apps;
        assert!(wants_glass(&apps, "explorer.exe", "CabinetWClass"));
        assert!(wants_glass(
            &apps,
            r"C:\Windows\EXPLORER.EXE",
            "CabinetWClass"
        ));
        assert!(!wants_glass(&apps, "explorer.exe", "Shell_TrayWnd"));
        assert!(!wants_glass(&apps, "explorer.exe", "Progman"));
        assert!(!wants_glass(&apps, "notepad.exe", "Notepad"));
    }

    #[test]
    fn other_apps_skip_shell_classes() {
        let apps = vec!["notepad.exe".to_string()];
        assert!(wants_glass(&apps, "notepad.exe", "Notepad"));
        assert!(!wants_glass(&apps, "notepad.exe", "tooltips_class32"));
    }

    #[test]
    fn sanitize_normalizes_and_dedupes() {
        let mut g = GlassSettings {
            apps: vec![
                "Explorer.EXE".into(),
                "explorer.exe".into(),
                "not a program".into(),
            ],
            ..Default::default()
        };
        g.sanitize();
        assert_eq!(g.apps, vec!["explorer.exe".to_string()]);
    }
}

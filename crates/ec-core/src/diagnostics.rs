//! Local log file with rotation and the diagnostics report.
//!
//! Nothing here is ever sent anywhere: the user exports a text file and
//! decides what to do with it. Personal path parts are redacted.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Rotate the log when it grows beyond this size.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// Replaces the user's profile path and name with placeholders.
/// Matching is case-insensitive (Windows paths are).
pub fn redact(text: &str, user_profile: Option<&str>, user_name: Option<&str>) -> String {
    let mut out = text.to_string();
    let mut replace = |needle: &str, placeholder: &str| {
        if needle.len() < 2 {
            return;
        }
        let lower = out.to_lowercase();
        let needle_lower = needle.to_lowercase();
        let mut result = String::with_capacity(out.len());
        let mut last = 0;
        // Byte offsets match because lowercasing ASCII paths keeps lengths;
        // for safety, fall back to exact replacement when lengths differ.
        if lower.len() != out.len() {
            out = out.replace(needle, placeholder);
            return;
        }
        for (i, _) in lower.match_indices(&needle_lower) {
            result.push_str(&out[last..i]);
            result.push_str(placeholder);
            last = i + needle.len();
        }
        result.push_str(&out[last..]);
        out = result;
    };
    if let Some(profile) = user_profile {
        replace(profile, "%USERPROFILE%");
        // JSON escapes backslashes; redact that spelling too.
        replace(&profile.replace('\\', "\\\\"), "%USERPROFILE%");
    }
    if let Some(name) = user_name {
        replace(name, "%USERNAME%");
    }
    out
}

/// Appends lines to `eclipse.log`, rotating to `eclipse.1.log` when full.
pub struct LogFile {
    path: PathBuf,
    lock: Mutex<()>,
}

impl LogFile {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            path: dir.as_ref().join("eclipse.log"),
            lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn previous_path(&self) -> PathBuf {
        self.path.with_file_name("eclipse.1.log")
    }

    pub fn append(&self, line: &str) {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if fs::metadata(&self.path).is_ok_and(|m| m.len() >= MAX_LOG_BYTES) {
            let _ = fs::rename(&self.path, self.previous_path());
        }
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(f, "{line}");
        }
    }

    /// The last `n` lines across the previous and current files.
    pub fn tail(&self, n: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for path in [self.previous_path(), self.path.clone()] {
            if let Ok(text) = fs::read_to_string(path) {
                lines.extend(text.lines().map(str::to_string));
            }
        }
        let skip = lines.len().saturating_sub(n);
        lines.split_off(skip)
    }
}

/// One section of the diagnostics report.
pub struct Section {
    pub title: &'static str,
    pub body: String,
}

/// Plain-text report: titled sections, redacted as a whole.
pub fn report(sections: &[Section], user_profile: Option<&str>, user_name: Option<&str>) -> String {
    let mut text = String::from("Eclipse Custom — diagnostics report\n");
    text.push_str("Nothing in this file was sent anywhere. Review it before sharing.\n");
    for s in sections {
        text.push_str(&format!(
            "\n===== {} =====\n{}\n",
            s.title,
            s.body.trim_end()
        ));
    }
    redact(&text, user_profile, user_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_profile_and_name_case_insensitively() {
        let text = r"C:\Users\Misha\AppData x c:\users\misha\y Misha said";
        let r = redact(text, Some(r"C:\Users\Misha"), Some("Misha"));
        assert_eq!(
            r,
            r"%USERPROFILE%\AppData x %USERPROFILE%\y %USERNAME% said"
        );
    }

    #[test]
    fn redacts_json_escaped_paths() {
        let text = r#"{"dataDir":"C:\\Users\\Misha\\AppData"}"#;
        let r = redact(text, Some(r"C:\Users\Misha"), Some("Misha"));
        assert_eq!(r, r#"{"dataDir":"%USERPROFILE%\\AppData"}"#);
    }

    #[test]
    fn short_or_missing_needles_change_nothing() {
        assert_eq!(redact("abc", None, Some("a")), "abc");
        assert_eq!(redact("abc", None, None), "abc");
    }

    #[test]
    fn log_appends_tails_and_rotates() {
        let dir = tempfile::tempdir().unwrap();
        let log = LogFile::new(dir.path());
        for i in 0..5 {
            log.append(&format!("line {i}"));
        }
        assert_eq!(log.tail(2), vec!["line 3", "line 4"]);

        // Force a rotation by filling the file past the limit.
        std::fs::write(log.path(), vec![b'x'; MAX_LOG_BYTES as usize]).unwrap();
        log.append("after rotation");
        assert!(log.previous_path().exists());
        assert_eq!(
            std::fs::read_to_string(log.path()).unwrap(),
            "after rotation\n"
        );
        assert_eq!(log.tail(1), vec!["after rotation"]);
    }

    #[test]
    fn report_has_sections_and_is_redacted() {
        let r = report(
            &[Section {
                title: "Settings",
                body: r"path C:\Users\Misha\x".into(),
            }],
            Some(r"C:\Users\Misha"),
            Some("Misha"),
        );
        assert!(r.contains("===== Settings ====="));
        assert!(r.contains(r"%USERPROFILE%\x"));
        assert!(!r.contains("Misha"));
    }
}

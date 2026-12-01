//! `log` backend writing to `%LOCALAPPDATA%\EclipseCustom\logs\eclipse.log`.

use ec_core::diagnostics::LogFile;
use log::{LevelFilter, Log, Metadata, Record};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static LOGGER: OnceLock<FileLogger> = OnceLock::new();

struct FileLogger {
    file: LogFile,
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // Our own crates log at info; dependencies only warnings and errors.
        let ours = [
            "eclipse_custom",
            "ec_core",
            "ec_win",
            "ec_overlay",
            "ec_dock",
            "ec_discord",
        ]
        .iter()
        .any(|m| metadata.target().starts_with(m));
        metadata.level()
            <= if ours {
                log::Level::Info
            } else {
                log::Level::Warn
            }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let line = format!(
            "{secs} {:<5} {}: {}",
            record.level(),
            record.target(),
            record.args()
        );
        if cfg!(debug_assertions) {
            eprintln!("{line}");
        }
        self.file.append(&line);
    }

    fn flush(&self) {}
}

pub fn init(log_dir: &Path) {
    let logger = LOGGER.get_or_init(|| FileLogger {
        file: LogFile::new(log_dir),
    });
    if log::set_logger(logger).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
    // Panics end up in the log too (the release build has no console).
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default_hook(info);
    }));
}

/// The last `n` log lines, for the diagnostics report.
pub fn tail(n: usize) -> Vec<String> {
    LOGGER.get().map(|l| l.file.tail(n)).unwrap_or_default()
}

//! Win32 integration of Eclipse Custom.
//!
//! Only data collection lives here; decisions are made by `ec_core::governor`.

#![cfg(windows)]

mod process;
mod watcher;

pub use process::list_window_processes;
pub use watcher::spawn_system_watcher;

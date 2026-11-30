//! Win32 integration of Eclipse Custom.
//!
//! Only data collection lives here; decisions are made by `ec_core::governor`.

#![cfg(windows)]

pub mod cursors;
mod process;
mod watcher;

pub use process::list_window_processes;

/// Current month (1–12) in local time.
pub fn local_month() -> u32 {
    // SAFETY: returns a plain struct.
    u32::from(unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wMonth)
}
pub use watcher::spawn_system_watcher;

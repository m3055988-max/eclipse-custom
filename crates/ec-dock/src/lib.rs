//! The dock: a native window at a screen edge with pinned and running apps,
//! rendered with DirectComposition + Direct2D on its own thread.
//!
//! While hidden the window, GPU resources and AppBar reservation are released
//! and the thread blocks on its channel. While shown it redraws only during
//! animations; otherwise it wakes once a second (and on foreground changes)
//! to rescan running windows.

#![cfg(windows)]

mod catalog;
mod gfx;
mod launcher;
mod preview;
mod render;
mod thread;
pub mod widget;
mod window;

use ec_core::dock::{DockItem, DockSettings};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};

/// Localized menu and tooltip texts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DockLabels {
    pub start: String,
    pub open_new: String,
    pub pin: String,
    pub unpin: String,
    pub close_window: String,
    /// Contains `{n}`.
    pub close_all: String,
    pub settings: String,
    pub open_app: String,
    pub downloads: String,
    pub recycle_bin: String,
    /// Launcher texts.
    pub search: String,
    pub all_apps: String,
    pub nothing_found: String,
    pub shut_down: String,
    pub restart: String,
    pub sign_out: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DockConfig {
    pub settings: DockSettings,
    /// Enabled, not quarantined, no fullscreen app in front.
    pub visible: bool,
    /// Keep the system taskbar hidden (dock on, even while it steps aside
    /// for a fullscreen app).
    pub hide_taskbar: bool,
    pub labels: DockLabels,
}

/// What the dock asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum DockEvent {
    Pin(DockItem),
    /// Launch path of the pinned item to remove.
    Unpin(String),
    OpenSettings,
    /// Show the Eclipse Custom window (its tray icon is hidden with the taskbar).
    OpenApp,
    /// New order of the pinned items (launch paths) after a drag.
    Reorder(Vec<String>),
    /// The taskbar's pins, copied the first time the dock is shown.
    ImportPins(Vec<DockItem>),
}

pub type EventSink = Arc<dyn Fn(DockEvent) + Send + Sync>;

/// Wakes the dock thread out of its message wait.
pub(crate) const WM_WAKE: u32 = WM_APP + 7;

/// Set by the Win key hook thread; the dock thread opens or closes the launcher.
pub(crate) static LAUNCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct Dock {
    tx: Sender<DockConfig>,
    thread_id: Arc<std::sync::atomic::AtomicU32>,
}

impl Dock {
    pub fn spawn(events: EventSink) -> Self {
        let (tx, rx) = channel();
        let thread_id = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let id = thread_id.clone();
        std::thread::Builder::new()
            .name("ec-dock".into())
            .spawn(move || thread::run(rx, id, events))
            .expect("failed to spawn dock thread");
        Self { tx, thread_id }
    }

    pub fn update(&self, config: DockConfig) {
        let _ = self.tx.send(config);
        let id = self.thread_id.load(std::sync::atomic::Ordering::Acquire);
        if id != 0 {
            // SAFETY: posting to a thread id; harmless if the thread is gone.
            unsafe {
                let _ = PostThreadMessageW(id, WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

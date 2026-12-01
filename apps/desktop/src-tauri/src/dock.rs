//! The dock service: shows the native dock, keeps the taskbar auto-hidden
//! while it is on (journaled, restored on exit, reset and after crashes) and
//! applies the dock's requests (pin, unpin, open settings) to the settings.

use crate::governor::Governor;
use crate::i18n::{tr, Key};
use crate::session::Session;
use crate::state::AppState;
use ec_core::journal::{Area, RegValue};
use ec_core::session::Module;
use ec_core::settings::Settings;
use ec_dock::{Dock, DockConfig, DockEvent, DockLabels};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime};

const APPBAR_KEY: &str = "shell:appbar";
const APPBAR_NAME: &str = "autoHide";
/// Taskbar alignment; Start opens at the taskbar's alignment, so it is
/// centered over the dock while the system taskbar is hidden.
const ALIGN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const ALIGN_NAME: &str = "TaskbarAl";

pub struct DockService {
    dock: Dock,
}

impl DockService {
    pub fn spawn<R: Runtime>(app: AppHandle<R>) -> Self {
        let sink = Arc::new(move |event: DockEvent| on_event(&app, event));
        Self {
            dock: Dock::spawn(sink),
        }
    }
}

fn labels(settings: &Settings) -> DockLabels {
    let l = settings.language;
    DockLabels {
        start: tr(l, Key::DockStart).into(),
        open_new: tr(l, Key::DockOpenNew).into(),
        pin: tr(l, Key::DockPin).into(),
        unpin: tr(l, Key::DockUnpin).into(),
        close_window: tr(l, Key::DockCloseWindow).into(),
        close_all: tr(l, Key::DockCloseAll).into(),
        settings: tr(l, Key::DockSettings).into(),
        open_app: tr(l, Key::DockOpenApp).into(),
        downloads: tr(l, Key::DockDownloads).into(),
        recycle_bin: tr(l, Key::DockRecycleBin).into(),
        search: tr(l, Key::LauncherSearch).into(),
        all_apps: tr(l, Key::LauncherAllApps).into(),
        nothing_found: tr(l, Key::LauncherNothing).into(),
        shut_down: tr(l, Key::LauncherShutDown).into(),
        restart: tr(l, Key::LauncherRestart).into(),
        sign_out: tr(l, Key::LauncherSignOut).into(),
    }
}

fn on_event<R: Runtime>(app: &AppHandle<R>, event: DockEvent) {
    let state = app.state::<AppState>();
    let result = match event {
        DockEvent::Pin(item) => state.update_settings(|s| {
            if !s.dock.is_pinned(&item.path) {
                s.dock.pinned.push(item);
            }
        }),
        DockEvent::Unpin(path) => state.update_settings(|s| {
            let key = ec_core::dock::normalize_key(&path);
            s.dock
                .pinned
                .retain(|i| ec_core::dock::normalize_key(&i.path) != key);
        }),
        DockEvent::Reorder(order) => state.update_settings(|s| {
            let key = |p: &str| ec_core::dock::normalize_key(p);
            let mut pinned = std::mem::take(&mut s.dock.pinned);
            let mut sorted = Vec::new();
            for path in &order {
                if let Some(i) = pinned.iter().position(|it| key(&it.path) == key(path)) {
                    sorted.push(pinned.remove(i));
                }
            }
            sorted.extend(pinned);
            s.dock.pinned = sorted;
        }),
        DockEvent::ImportPins(items) => state.update_settings(|s| {
            if !s.dock.pins_imported {
                s.dock.pins_imported = true;
                for item in items {
                    if !s.dock.is_pinned(&item.path) {
                        s.dock.pinned.push(item);
                    }
                }
            }
        }),
        DockEvent::OpenApp => {
            crate::window::show_main_window(app);
            return;
        }
        DockEvent::OpenSettings => {
            crate::window::show_main_window(app);
            let _ = app.emit("navigate", "dock");
            return;
        }
    };
    match result {
        Ok(settings) => {
            let _ = app.emit("settings-changed", &settings);
            sync(app);
        }
        Err(e) => log::warn!("dock: could not save settings: {e}"),
    }
}

/// Applies settings, quarantine and fullscreen state to the dock and taskbar.
pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    let Some(service) = app.try_state::<DockService>() else {
        return;
    };
    let settings = app.state::<AppState>().snapshot();
    let session = app.state::<Session>();
    let on = settings.dock.enabled && !session.is_quarantined(Module::Dock);
    let fullscreen = app.state::<Governor>().fullscreen_in_front();
    session.set_module_active(Module::Dock, on);
    service.dock.update(DockConfig {
        settings: settings.dock.clone(),
        visible: on && !fullscreen,
        hide_taskbar: on && settings.dock.autohide_taskbar && settings.dock.hide_taskbar,
        labels: labels(&settings),
    });
    if on && settings.dock.autohide_taskbar {
        hide_taskbar(app);
        if settings.dock.hide_taskbar {
            center_start(app);
        }
    } else {
        restore_taskbar(app);
    }
}

fn hide_taskbar<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let original = ec_win::apps::taskbar_autohide();
    {
        let mut journal = state.journal();
        if journal.record(
            Area::Taskbar,
            APPBAR_KEY,
            APPBAR_NAME,
            Some(RegValue::Dword {
                data: u32::from(original),
            }),
        ) {
            // The original must be on disk before the system is touched.
            if let Err(e) = state.journal_store.save(&journal) {
                log::warn!("dock: journal not saved, taskbar left as is: {e}");
                journal.forget(Area::Taskbar);
                return;
            }
        }
    }
    if !original {
        ec_win::apps::set_taskbar_autohide(true);
        log::info!("dock: taskbar auto-hide on");
    }
}

/// Centers the taskbar alignment (and so the Start menu); original journaled first.
fn center_start<R: Runtime>(app: &AppHandle<R>) {
    let original = match ec_win::cursors::read_value(ALIGN_KEY, ALIGN_NAME) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("dock: taskbar alignment unreadable, left as is: {e}");
            return;
        }
    };
    if original == Some(RegValue::Dword { data: 1 }) {
        return; // already centered
    }
    let state = app.state::<AppState>();
    {
        let mut journal = state.journal();
        if journal.record(Area::Taskbar, ALIGN_KEY, ALIGN_NAME, original) {
            if let Err(e) = state.journal_store.save(&journal) {
                log::warn!("dock: journal not saved, alignment left as is: {e}");
                return;
            }
        }
    }
    if ec_win::cursors::write_value(ALIGN_KEY, ALIGN_NAME, &RegValue::Dword { data: 1 }).is_ok() {
        ec_win::apps::notify_tray_settings();
        log::info!("dock: Start menu centered");
    }
}

/// Puts the taskbar back the way it was before the dock (if we changed it).
pub fn restore_taskbar<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let mut journal = state.journal();
    if !journal.has_area(Area::Taskbar) {
        return;
    }
    // Also after a crash while the taskbar was fully hidden.
    if ec_win::apps::set_taskbars_visible(true) {
        log::info!("dock: system taskbar shown");
    }
    for entry in journal.area(Area::Taskbar) {
        if entry.name == ALIGN_NAME {
            match ec_win::cursors::set_or_delete(&entry.key, &entry.name, entry.original.as_ref()) {
                Ok(()) => {
                    ec_win::apps::notify_tray_settings();
                    log::info!("dock: taskbar alignment restored");
                }
                Err(e) => log::warn!("dock: taskbar alignment not restored: {e}"),
            }
        } else if let Some(RegValue::Dword { data }) = entry.original {
            ec_win::apps::set_taskbar_autohide(data != 0);
            log::info!("dock: taskbar auto-hide restored to {}", data != 0);
        }
    }
    journal.forget(Area::Taskbar);
    if let Err(e) = state.journal_store.save(&journal) {
        log::warn!("dock: journal not saved after restore: {e}");
    }
}

/// On exit: hide the dock and give the taskbar back.
pub fn shutdown<R: Runtime>(app: &AppHandle<R>) {
    if let Some(service) = app.try_state::<DockService>() {
        let settings = app.state::<AppState>().snapshot();
        service.dock.update(DockConfig {
            settings: settings.dock.clone(),
            visible: false,
            hide_taskbar: false,
            labels: labels(&settings),
        });
    }
    restore_taskbar(app);
}

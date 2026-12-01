//! Discord Rich Presence service (ADR-0055): decides what to show from the
//! settings, the schedule, idle time and fullscreen games, and feeds the
//! `ec-discord` client. Official local IPC only; no user token anywhere.

use crate::governor::Governor;
use crate::i18n::{tr, Key};
use crate::session::Session;
use crate::state::AppState;
use crate::{cursors, tray};
use ec_core::presence::{
    activity, decide, next_preset_id, scheduled_preset, Desired, Situation, Vars,
};
use ec_core::seasons::Season;
use ec_core::session::Module;
use ec_core::settings::{is_valid_app_id, Language, Settings};
use ec_discord::{PresenceClient, Status};
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// The app's own Application ID from the Discord Developer Portal (public,
/// not a secret). Users can enter their own in settings.
pub const BUILTIN_APP_ID: &str = "1577054307608436776";

pub const STATUS_EVENT: &str = "discord-status";
/// Re-evaluates idle time, the schedule and variables this often.
const REFRESH: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum UiStatus {
    Off,
    NoAppId,
    Idle,
    WaitingForDiscord,
    Connected { user: Option<String> },
    Error { message: String },
}

struct Inner {
    status: Status,
    /// Preset currently shown and since when (Unix seconds).
    shown: Option<(String, u64)>,
    /// The activity last sent to Discord (for the widget).
    last: Option<Value>,
}

pub struct DiscordService {
    client: PresenceClient,
    inner: Mutex<Inner>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl DiscordService {
    pub fn spawn<R: Runtime>(app: AppHandle<R>) -> Self {
        let handle = app.clone();
        let client = PresenceClient::spawn(move |status| {
            if let Some(service) = handle.try_state::<DiscordService>() {
                service.lock().status = status;
                let _ = handle.emit(STATUS_EVENT, ui_status(&handle));
                crate::widget::sync(&handle);
            }
        });
        // Periodic refresh for idle time, schedule windows and variables.
        std::thread::Builder::new()
            .name("ec-discord-refresh".into())
            .spawn(move || loop {
                std::thread::sleep(REFRESH);
                sync(&app);
            })
            .expect("failed to spawn Discord refresh thread");
        Self {
            client,
            inner: Mutex::new(Inner {
                status: Status::Idle,
                shown: None,
                last: None,
            }),
        }
    }

    /// The activity on screen and the id of its preset.
    pub fn current(&self) -> (Option<Value>, Option<String>) {
        let inner = self.lock();
        (
            inner.last.clone(),
            inner.shown.as_ref().map(|(id, _)| id.clone()),
        )
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Clears the status in Discord (app exit). Waits briefly.
    pub fn shutdown(&self) {
        self.client.shutdown(Duration::from_millis(1500));
    }
}

pub fn effective_app_id(settings: &Settings) -> Option<String> {
    let custom = settings.discord.custom_app_id.trim();
    if is_valid_app_id(custom) {
        return Some(custom.to_string());
    }
    is_valid_app_id(BUILTIN_APP_ID).then(|| BUILTIN_APP_ID.to_string())
}

pub fn ui_status<R: Runtime>(app: &AppHandle<R>) -> UiStatus {
    let settings = app.state::<AppState>().snapshot();
    if !settings.discord.enabled || app.state::<Session>().is_quarantined(Module::Discord) {
        return UiStatus::Off;
    }
    if effective_app_id(&settings).is_none() {
        return UiStatus::NoAppId;
    }
    match app.state::<DiscordService>().lock().status.clone() {
        Status::Idle => UiStatus::Idle,
        Status::WaitingForDiscord => UiStatus::WaitingForDiscord,
        Status::Connected { user } => UiStatus::Connected { user },
        Status::Error(message) => UiStatus::Error { message },
    }
}

fn season_name(season: Season, lang: Language) -> &'static str {
    match (season, lang) {
        (Season::Winter, Language::Ru) => "Зима",
        (Season::Spring, Language::Ru) => "Весна",
        (Season::Summer, Language::Ru) => "Лето",
        (Season::Autumn, Language::Ru) => "Осень",
        (Season::Winter, Language::En) => "Winter",
        (Season::Spring, Language::En) => "Spring",
        (Season::Summer, Language::En) => "Summer",
        (Season::Autumn, Language::En) => "Autumn",
    }
}

fn season_key(season: Season) -> &'static str {
    match season {
        Season::Winter => "season_winter",
        Season::Spring => "season_spring",
        Season::Summer => "season_summer",
        Season::Autumn => "season_autumn",
    }
}

/// Values for `{variables}` from the current app state.
pub fn vars<R: Runtime>(app: &AppHandle<R>, settings: &Settings) -> Vars {
    let lang = settings.language;
    let season = settings.season_choice.resolve(ec_win::local_month());
    let cursors = settings
        .cursor_set
        .as_ref()
        .and_then(|id| {
            cursors::list(app)
                .ok()?
                .into_iter()
                .find(|s| &s.id == id)
                .map(|s| match lang {
                    Language::Ru => s.name.ru,
                    Language::En => s.name.en,
                })
        })
        .unwrap_or_else(|| tr(lang, Key::DiscordVarWindowsCursors).to_string());
    let running = app
        .state::<Governor>()
        .status()
        .is_some_and(|s| s.run.is_running());
    let effects = tr(
        lang,
        match (settings.effects_enabled, running) {
            (false, _) => Key::DiscordVarEffectsOff,
            (true, true) => Key::DiscordVarEffectsOn,
            (true, false) => Key::DiscordVarEffectsPaused,
        },
    );
    Vars {
        season: season_name(season, lang).to_string(),
        season_image: season_key(season).to_string(),
        cursors,
        effects: effects.to_string(),
    }
}

/// Recomputes what Discord should show and sends it to the client.
pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    let Some(service) = app.try_state::<DiscordService>() else {
        return;
    };
    let settings = app.state::<AppState>().snapshot();
    let d = &settings.discord;
    let session = app.state::<Session>();
    let quarantined = session.is_quarantined(Module::Discord);
    let base_app_id = effective_app_id(&settings);

    let (weekday, minute) = ec_win::local_weekday_minute();
    let idle = d.idle_minutes > 0 && ec_win::idle_seconds() >= u64::from(d.idle_minutes) * 60;
    let scheduled = if d.schedule_enabled {
        scheduled_preset(&d.schedule, weekday, minute)
    } else {
        None
    };
    let desired = decide(&Situation {
        enabled: d.enabled && !quarantined && base_app_id.is_some(),
        hide_in_games: d.hide_in_games,
        game_active: app.state::<Governor>().fullscreen_in_front(),
        idle,
        idle_preset: d.idle_preset.as_deref(),
        scheduled,
        selected: &d.selected,
    });

    // A preset may be its own "game" (another Discord application).
    let mut app_id = base_app_id.clone();
    let payload: Option<Value> = match desired {
        Desired::Clear => {
            service.lock().shown = None;
            None
        }
        Desired::Show(id) => match d.preset(id) {
            None => None,
            Some(preset) => {
                if is_valid_app_id(preset.app_id.trim()) {
                    app_id = Some(preset.app_id.trim().to_string());
                }
                let t = now();
                let activated = {
                    let mut inner = service.lock();
                    match &inner.shown {
                        Some((shown, since)) if shown == id => *since,
                        _ => {
                            inner.shown = Some((id.to_string(), t));
                            t
                        }
                    }
                };
                Some(activity(preset, &vars(app, &settings), activated, t))
            }
        },
    };
    service.lock().last = payload.clone();
    session.set_module_active(Module::Discord, payload.is_some());
    service.client.set_app_id(app_id.as_deref().unwrap_or(""));
    service.client.set_activity(payload);
    let _ = app.emit(STATUS_EVENT, ui_status(app));
    crate::widget::sync(app);
}

fn update<R: Runtime>(app: &AppHandle<R>, f: impl FnOnce(&mut Settings)) {
    if let Err(e) = app.state::<AppState>().update_settings(f) {
        log::warn!("could not save Discord settings: {e}");
    }
    tray::refresh(app);
    sync(app);
}

pub fn select_preset<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let id = id.to_string();
    update(app, |s| {
        if s.discord.preset(&id).is_some() {
            s.discord.selected = id;
        }
    });
}

pub fn toggle_enabled<R: Runtime>(app: &AppHandle<R>) {
    update(app, |s| s.discord.enabled = !s.discord.enabled);
}

/// Ctrl+Alt+D: next preset (and turn the status on if it was off).
pub fn next_preset<R: Runtime>(app: &AppHandle<R>) {
    update(app, |s| {
        if !s.discord.enabled {
            s.discord.enabled = true;
            return;
        }
        if let Some(next) = next_preset_id(&s.discord.presets, &s.discord.selected) {
            s.discord.selected = next.to_string();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_app_id_is_valid() {
        assert!(is_valid_app_id(BUILTIN_APP_ID));
    }
}

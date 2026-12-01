//! Discord companion widget (ADR-0081): mirrors what Discord currently shows
//! in a small card on the desktop; its clicks switch presets.

use crate::discord::{self, DiscordService, UiStatus};
use crate::governor::Governor;
use crate::i18n::{tr, Key};
use crate::state::AppState;
use ec_core::presence::widget_card;
use ec_dock::widget::{Widget, WidgetConfig, WidgetEvent, WidgetLabels};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub struct WidgetService {
    widget: Widget,
}

impl WidgetService {
    pub fn spawn<R: Runtime>(app: AppHandle<R>) -> Self {
        let sink = Arc::new(move |event: WidgetEvent| on_event(&app, event));
        Self {
            widget: Widget::spawn(sink),
        }
    }
}

fn on_event<R: Runtime>(app: &AppHandle<R>, event: WidgetEvent) {
    match event {
        WidgetEvent::Next => discord::next_preset(app),
        WidgetEvent::Select(id) => discord::select_preset(app, &id),
        WidgetEvent::Hide => {
            match app
                .state::<AppState>()
                .update_settings(|s| s.discord.widget = false)
            {
                Ok(settings) => {
                    let _ = app.emit("settings-changed", settings);
                }
                Err(e) => log::warn!("widget: could not save settings: {e}"),
            }
            sync(app);
        }
        WidgetEvent::OpenSettings => {
            crate::window::show_main_window(app);
            let _ = app.emit("navigate", "discord");
        }
    }
}

/// Shows, hides or refreshes the widget from the Discord service state.
pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    let Some(service) = app.try_state::<WidgetService>() else {
        return;
    };
    let settings = app.state::<AppState>().snapshot();
    let d = &settings.discord;
    let l = settings.language;
    let (activity, shown) = app
        .try_state::<DiscordService>()
        .map(|s| s.current())
        .unwrap_or_default();
    let fullscreen = app.state::<Governor>().fullscreen_in_front();
    let visible = d.enabled && d.widget && activity.is_some() && !fullscreen;
    let preset_name = shown
        .as_deref()
        .and_then(|id| d.preset(id))
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let card = activity
        .as_ref()
        .map(|a| widget_card(a, "Eclipse Custom", &preset_name))
        .unwrap_or_default();
    let status = match discord::ui_status(app) {
        UiStatus::Connected { .. } => None,
        _ => Some(tr(l, Key::WidgetWaiting).to_string()),
    };
    service.widget.update(WidgetConfig {
        visible,
        corner: d.widget_corner,
        card,
        status,
        presets: d
            .presets
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect(),
        selected: shown.unwrap_or_else(|| d.selected.clone()),
        labels: WidgetLabels {
            elapsed: tr(l, Key::WidgetElapsed).into(),
            left: tr(l, Key::WidgetLeft).into(),
            settings: tr(l, Key::WidgetSettings).into(),
            hide: tr(l, Key::WidgetHide).into(),
        },
    });
}

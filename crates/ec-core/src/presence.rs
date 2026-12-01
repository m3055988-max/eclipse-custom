//! Discord Rich Presence: presets, validation, variables, schedule and the
//! "what to show now" decision. Pure logic; the IPC client is in `ec-discord`.
//!
//! Only the official local IPC is used (ADR-0055): no user tokens, no
//! automation of a user account, nothing leaves the machine except to the
//! local Discord client.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Discord limits (text fields must be 2–128 characters when present).
pub const TEXT_MIN: usize = 2;
pub const TEXT_MAX: usize = 128;
pub const BUTTON_LABEL_MAX: usize = 32;
pub const BUTTON_URL_MAX: usize = 512;
pub const MAX_BUTTONS: usize = 2;
pub const MAX_PRESETS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityKind {
    #[default]
    Playing,
    Listening,
    Watching,
    Competing,
}

impl ActivityKind {
    /// Activity type number in the Discord protocol.
    pub fn code(self) -> u8 {
        match self {
            ActivityKind::Playing => 0,
            ActivityKind::Listening => 2,
            ActivityKind::Watching => 3,
            ActivityKind::Competing => 5,
        }
    }
}

/// Which text Discord shows after "Playing" in the member list and short
/// status (`status_display_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusDisplay {
    /// The game name.
    #[default]
    Name,
    State,
    Details,
}

impl StatusDisplay {
    pub fn code(self) -> u8 {
        match self {
            StatusDisplay::Name => 0,
            StatusDisplay::State => 1,
            StatusDisplay::Details => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum Timer {
    #[default]
    None,
    /// "for 12:34", counting from when the preset became active.
    Elapsed,
    /// "12:34 left", counting down from activation.
    Countdown { minutes: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PresetButton {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    /// The "game": a Discord Application ID whose name is shown after
    /// "Playing". Empty = the app-wide ID (Eclipse Custom or the user's own).
    pub app_id: String,
    /// Shown as the game name where Discord allows it (`name` field);
    /// empty = the application's own name.
    pub game_name: String,
    pub status_display: StatusDisplay,
    pub kind: ActivityKind,
    pub details: String,
    pub state: String,
    /// Asset key uploaded to the Discord app, a variable such as
    /// `{season_image}`, or an https URL.
    pub large_image: String,
    pub large_text: String,
    pub small_image: String,
    pub small_text: String,
    pub timer: Timer,
    /// `(current, max)`; shown as "(2 of 4)".
    pub party: Option<(u32, u32)>,
    pub buttons: Vec<PresetButton>,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Eclipse".into(),
            app_id: String::new(),
            game_name: String::new(),
            status_display: StatusDisplay::Name,
            kind: ActivityKind::Playing,
            details: "{season} на рабочем столе".into(),
            state: "Эффекты: {effects}".into(),
            large_image: "{season_image}".into(),
            large_text: "Eclipse Custom".into(),
            small_image: String::new(),
            small_text: String::new(),
            timer: Timer::Elapsed,
            party: None,
            buttons: Vec::new(),
        }
    }
}

/// Which field is wrong and why (an i18n key on the UI side).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldError {
    pub field: String,
    pub problem: Problem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    TooShort,
    TooLong,
    Required,
    BadUrl,
    TooMany,
    PartyInvalid,
    BadAppId,
}

/// Discord Application IDs are snowflakes: 17–20 digits.
pub fn is_valid_app_id(id: &str) -> bool {
    (17..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn check_text(errors: &mut Vec<FieldError>, field: &str, value: &str) {
    let n = chars(value.trim());
    if n == 0 {
        return;
    }
    let problem = if n < TEXT_MIN {
        Problem::TooShort
    } else if n > TEXT_MAX {
        Problem::TooLong
    } else {
        return;
    };
    errors.push(FieldError {
        field: field.into(),
        problem,
    });
}

fn is_https(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://") && u.len() > "https://".len() && !u.contains(char::is_whitespace)
}

/// Checks a preset against Discord's limits. Texts may contain variables;
/// lengths are checked on the template (the rendered text is truncated).
pub fn validate(preset: &Preset) -> Vec<FieldError> {
    let mut errors = Vec::new();
    if preset.name.trim().is_empty() {
        errors.push(FieldError {
            field: "name".into(),
            problem: Problem::Required,
        });
    }
    let app_id = preset.app_id.trim();
    if !app_id.is_empty() && !is_valid_app_id(app_id) {
        errors.push(FieldError {
            field: "appId".into(),
            problem: Problem::BadAppId,
        });
    }
    for (field, value) in [
        ("gameName", &preset.game_name),
        ("details", &preset.details),
        ("state", &preset.state),
        ("largeText", &preset.large_text),
        ("smallText", &preset.small_text),
    ] {
        check_text(&mut errors, field, value);
    }
    for (field, value) in [
        ("largeImage", &preset.large_image),
        ("smallImage", &preset.small_image),
    ] {
        let v = value.trim();
        if v.contains("://") && !is_https(v) {
            errors.push(FieldError {
                field: field.into(),
                problem: Problem::BadUrl,
            });
        }
    }
    if preset.buttons.len() > MAX_BUTTONS {
        errors.push(FieldError {
            field: "buttons".into(),
            problem: Problem::TooMany,
        });
    }
    for (i, b) in preset.buttons.iter().enumerate() {
        let n = chars(b.label.trim());
        if n == 0 {
            errors.push(FieldError {
                field: format!("buttons.{i}.label"),
                problem: Problem::Required,
            });
        } else if n > BUTTON_LABEL_MAX {
            errors.push(FieldError {
                field: format!("buttons.{i}.label"),
                problem: Problem::TooLong,
            });
        }
        if !is_https(&b.url) || b.url.len() > BUTTON_URL_MAX {
            errors.push(FieldError {
                field: format!("buttons.{i}.url"),
                problem: Problem::BadUrl,
            });
        }
    }
    if let Some((cur, max)) = preset.party {
        if max == 0 || cur > max {
            errors.push(FieldError {
                field: "party".into(),
                problem: Problem::PartyInvalid,
            });
        }
    }
    errors
}

/// Values for `{variables}` in preset texts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vars {
    /// Localized season name, e.g. "Зима".
    pub season: String,
    /// Asset key of the season picture, e.g. "season_winter".
    pub season_image: String,
    /// Cursor set name, or the Windows default name.
    pub cursors: String,
    /// Localized effects state, e.g. "работают".
    pub effects: String,
}

/// Replaces known `{variables}`; unknown ones are left as typed.
pub fn render(template: &str, vars: &Vars) -> String {
    template
        .replace("{season}", &vars.season)
        .replace("{season_image}", &vars.season_image)
        .replace("{cursors}", &vars.cursors)
        .replace("{effects}", &vars.effects)
}

/// Renders, trims and enforces Discord's length limit on a text field.
fn render_text(template: &str, vars: &Vars) -> Option<String> {
    let text = render(template, vars).trim().to_string();
    if chars(&text) < TEXT_MIN {
        return None;
    }
    Some(text.chars().take(TEXT_MAX).collect())
}

/// The `activity` object for SET_ACTIVITY. `activated` and `now` are Unix
/// seconds (when the preset became active, and the current time).
pub fn activity(preset: &Preset, vars: &Vars, activated: u64, now: u64) -> Value {
    let mut a = Map::new();
    a.insert("type".into(), preset.kind.code().into());
    if let Some(n) = render_text(&preset.game_name, vars) {
        a.insert("name".into(), n.into());
    }
    a.insert(
        "status_display_type".into(),
        preset.status_display.code().into(),
    );
    if let Some(d) = render_text(&preset.details, vars) {
        a.insert("details".into(), d.into());
    }
    if let Some(s) = render_text(&preset.state, vars) {
        a.insert("state".into(), s.into());
    }

    let mut assets = Map::new();
    for (key, value) in [
        ("large_image", render(&preset.large_image, vars)),
        ("small_image", render(&preset.small_image, vars)),
    ] {
        let v = value.trim();
        if !v.is_empty() {
            assets.insert(key.into(), v.into());
        }
    }
    for (key, template) in [
        ("large_text", &preset.large_text),
        ("small_text", &preset.small_text),
    ] {
        if let Some(t) = render_text(template, vars) {
            assets.insert(key.into(), t.into());
        }
    }
    if !assets.is_empty() {
        a.insert("assets".into(), Value::Object(assets));
    }

    match preset.timer {
        Timer::None => {}
        Timer::Elapsed => {
            a.insert("timestamps".into(), json!({ "start": activated }));
        }
        Timer::Countdown { minutes } => {
            let end = activated + u64::from(minutes) * 60;
            if end > now {
                a.insert("timestamps".into(), json!({ "end": end }));
            }
        }
    }

    if let Some((cur, max)) = preset.party {
        if max > 0 && cur <= max {
            a.insert(
                "party".into(),
                json!({ "id": format!("eclipse-{}", preset.id), "size": [cur, max] }),
            );
        }
    }

    let buttons: Vec<Value> = preset
        .buttons
        .iter()
        .take(MAX_BUTTONS)
        .filter(|b| !b.label.trim().is_empty() && is_https(&b.url))
        .map(|b| {
            let label: String = b.label.trim().chars().take(BUTTON_LABEL_MAX).collect();
            json!({ "label": label, "url": b.url.trim() })
        })
        .collect();
    if !buttons.is_empty() {
        a.insert("buttons".into(), Value::Array(buttons));
    }
    Value::Object(a)
}

/// A time window that selects a preset, e.g. "weekdays 9:00–18:00 → Work".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRule {
    pub preset_id: String,
    /// Bit 0 = Monday … bit 6 = Sunday.
    pub days: u8,
    /// Minutes after midnight; `to` < `from` means the window crosses midnight.
    pub from: u16,
    pub to: u16,
}

pub const ALL_DAYS: u8 = 0b111_1111;

impl ScheduleRule {
    /// `weekday`: 0 = Monday … 6 = Sunday; `minute`: minutes after midnight.
    pub fn matches(&self, weekday: u8, minute: u16) -> bool {
        let day = |d: u8| self.days & (1 << (d % 7)) != 0;
        if self.from == self.to {
            return day(weekday); // whole day
        }
        if self.from < self.to {
            day(weekday) && minute >= self.from && minute < self.to
        } else if minute >= self.from {
            // Evening part of an overnight window belongs to today's rule.
            day(weekday)
        } else {
            // Early-morning part belongs to yesterday's rule.
            minute < self.to && day((weekday + 6) % 7)
        }
    }
}

/// First matching rule wins.
pub fn scheduled_preset(rules: &[ScheduleRule], weekday: u8, minute: u16) -> Option<&str> {
    rules
        .iter()
        .find(|r| r.matches(weekday, minute))
        .map(|r| r.preset_id.as_str())
}

/// Inputs for deciding what Discord shows right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Situation<'a> {
    pub enabled: bool,
    pub hide_in_games: bool,
    /// A fullscreen game/app is in front (Discord shows the game itself).
    pub game_active: bool,
    pub idle: bool,
    pub idle_preset: Option<&'a str>,
    pub scheduled: Option<&'a str>,
    pub selected: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desired<'a> {
    Clear,
    Show(&'a str),
}

/// Priority: off → game → idle → schedule → the user's selected preset.
pub fn decide<'a>(s: &Situation<'a>) -> Desired<'a> {
    if !s.enabled || (s.hide_in_games && s.game_active) {
        return Desired::Clear;
    }
    if s.idle {
        return match s.idle_preset {
            Some(id) => Desired::Show(id),
            None => Desired::Clear,
        };
    }
    Desired::Show(s.scheduled.unwrap_or(s.selected))
}

/// Next preset after `current` (wraps around), for the hotkey and tray.
pub fn next_preset_id<'a>(presets: &'a [Preset], current: &str) -> Option<&'a str> {
    if presets.is_empty() {
        return None;
    }
    let i = presets
        .iter()
        .position(|p| p.id == current)
        .unwrap_or(presets.len() - 1);
    Some(presets[(i + 1) % presets.len()].id.as_str())
}

/// What the desktop widget shows, taken from the activity sent to Discord.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WidgetCard {
    /// The "game" name (activity `name`) or the app name.
    pub title: String,
    pub details: Option<String>,
    pub state: Option<String>,
    /// Unix seconds: elapsed timer start or countdown end.
    pub start: Option<u64>,
    pub end: Option<u64>,
    /// Name of the preset on screen.
    pub preset: String,
}

pub fn widget_card(activity: &Value, fallback_title: &str, preset: &str) -> WidgetCard {
    let text = |k: &str| {
        activity
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    let stamp = |k: &str| {
        activity
            .get("timestamps")
            .and_then(|t| t.get(k))
            .and_then(Value::as_u64)
    };
    WidgetCard {
        title: text("name").unwrap_or_else(|| fallback_title.to_string()),
        details: text("details"),
        state: text("state"),
        start: stamp("start"),
        end: stamp("end"),
        preset: preset.to_string(),
    }
}

/// `m:ss` under an hour, `h:mm:ss` above.
pub fn format_clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vars {
        Vars {
            season: "Зима".into(),
            season_image: "season_winter".into(),
            cursors: "Снег".into(),
            effects: "работают".into(),
        }
    }

    #[test]
    fn default_preset_is_valid_and_renders_variables() {
        let p = Preset::default();
        assert!(validate(&p).is_empty());
        let a = activity(&p, &vars(), 1000, 1500);
        assert_eq!(a["type"], 0);
        assert_eq!(a["details"], "Зима на рабочем столе");
        assert_eq!(a["state"], "Эффекты: работают");
        assert_eq!(a["assets"]["large_image"], "season_winter");
        assert_eq!(a["timestamps"]["start"], 1000);
    }

    #[test]
    fn empty_and_too_short_fields_are_omitted() {
        let p = Preset {
            details: String::new(),
            state: "x".into(),
            large_image: String::new(),
            large_text: String::new(),
            timer: Timer::None,
            ..Preset::default()
        };
        let a = activity(&p, &vars(), 0, 0);
        assert!(a.get("details").is_none());
        assert!(
            a.get("state").is_none(),
            "1 char is below Discord's minimum"
        );
        assert!(a.get("assets").is_none());
        assert!(a.get("timestamps").is_none());
    }

    #[test]
    fn rendered_text_is_truncated_to_128_chars() {
        let p = Preset {
            details: "{cursors}".into(),
            ..Preset::default()
        };
        let long = Vars {
            cursors: "ж".repeat(300),
            ..vars()
        };
        let a = activity(&p, &long, 0, 0);
        assert_eq!(a["details"].as_str().unwrap().chars().count(), TEXT_MAX);
    }

    #[test]
    fn validation_reports_each_problem() {
        let p = Preset {
            name: " ".into(),
            details: "a".into(),
            state: "b".repeat(129),
            large_image: "http://insecure.example/x.png".into(),
            party: Some((5, 4)),
            buttons: vec![
                PresetButton {
                    label: "".into(),
                    url: "https://ok.example".into(),
                },
                PresetButton {
                    label: "x".repeat(33),
                    url: "ftp://nope".into(),
                },
                PresetButton {
                    label: "third".into(),
                    url: "https://ok.example".into(),
                },
            ],
            ..Preset::default()
        };
        let errors: Vec<(String, Problem)> = validate(&p)
            .into_iter()
            .map(|e| (e.field, e.problem))
            .collect();
        for expected in [
            ("name".to_string(), Problem::Required),
            ("details".to_string(), Problem::TooShort),
            ("state".to_string(), Problem::TooLong),
            ("largeImage".to_string(), Problem::BadUrl),
            ("buttons".to_string(), Problem::TooMany),
            ("buttons.0.label".to_string(), Problem::Required),
            ("buttons.1.label".to_string(), Problem::TooLong),
            ("buttons.1.url".to_string(), Problem::BadUrl),
            ("party".to_string(), Problem::PartyInvalid),
        ] {
            assert!(
                errors.contains(&expected),
                "missing {expected:?} in {errors:?}"
            );
        }
    }

    #[test]
    fn buttons_party_and_countdown_in_payload() {
        let p = Preset {
            kind: ActivityKind::Watching,
            timer: Timer::Countdown { minutes: 10 },
            party: Some((2, 4)),
            buttons: vec![PresetButton {
                label: "Сайт".into(),
                url: "https://github.com/m3055988-max/eclipse-custom".into(),
            }],
            ..Preset::default()
        };
        let a = activity(&p, &vars(), 1000, 1200);
        assert_eq!(a["type"], 3);
        assert_eq!(a["timestamps"]["end"], 1600);
        assert_eq!(a["party"]["size"], json!([2, 4]));
        assert_eq!(a["buttons"][0]["label"], "Сайт");
        // A countdown that already ended is not sent.
        let late = activity(&p, &vars(), 1000, 5000);
        assert!(late.get("timestamps").is_none());
    }

    #[test]
    fn https_image_urls_pass_through() {
        let p = Preset {
            large_image: "https://example.com/a.png".into(),
            ..Preset::default()
        };
        assert!(validate(&p).is_empty());
        assert_eq!(
            activity(&p, &vars(), 0, 0)["assets"]["large_image"],
            "https://example.com/a.png"
        );
    }

    #[test]
    fn game_name_and_status_display_are_sent() {
        let p = Preset {
            game_name: "Night City {season}".into(),
            status_display: StatusDisplay::Details,
            ..Preset::default()
        };
        let a = activity(&p, &vars(), 0, 0);
        assert_eq!(a["name"], "Night City Зима");
        assert_eq!(a["status_display_type"], 2);

        let plain = activity(&Preset::default(), &vars(), 0, 0);
        assert!(plain.get("name").is_none());
        assert_eq!(plain["status_display_type"], 0);
    }

    #[test]
    fn preset_app_id_must_be_a_snowflake() {
        let bad = Preset {
            app_id: "12345".into(),
            ..Preset::default()
        };
        assert!(validate(&bad)
            .iter()
            .any(|e| e.field == "appId" && e.problem == Problem::BadAppId));
        let good = Preset {
            app_id: "1577054307608436776".into(),
            ..Preset::default()
        };
        assert!(validate(&good).is_empty());
    }

    fn rule(days: u8, from: u16, to: u16) -> ScheduleRule {
        ScheduleRule {
            preset_id: "r".into(),
            days,
            from,
            to,
        }
    }

    #[test]
    fn schedule_day_windows() {
        let work = rule(0b001_1111, 9 * 60, 18 * 60); // Mon–Fri 9–18
        assert!(work.matches(0, 9 * 60));
        assert!(work.matches(4, 17 * 60 + 59));
        assert!(!work.matches(4, 18 * 60));
        assert!(!work.matches(5, 12 * 60), "Saturday");
        assert!(!work.matches(2, 8 * 60 + 59));
    }

    #[test]
    fn schedule_overnight_windows_use_the_starting_day() {
        let night = rule(1 << 4, 22 * 60, 6 * 60); // Friday 22:00 – Saturday 06:00
        assert!(night.matches(4, 23 * 60)); // Fri 23:00
        assert!(night.matches(5, 3 * 60)); // Sat 03:00
        assert!(!night.matches(5, 23 * 60)); // Sat 23:00
        assert!(!night.matches(4, 3 * 60)); // Fri 03:00 (Thursday night)
    }

    #[test]
    fn whole_day_rule_and_first_match_wins() {
        let rules = vec![
            ScheduleRule {
                preset_id: "weekend".into(),
                days: 0b110_0000,
                from: 0,
                to: 0,
            },
            ScheduleRule {
                preset_id: "evening".into(),
                days: ALL_DAYS,
                from: 18 * 60,
                to: 23 * 60,
            },
        ];
        assert_eq!(scheduled_preset(&rules, 6, 19 * 60), Some("weekend"));
        assert_eq!(scheduled_preset(&rules, 2, 19 * 60), Some("evening"));
        assert_eq!(scheduled_preset(&rules, 2, 10 * 60), None);
    }

    #[test]
    fn decision_priorities() {
        let base = Situation {
            enabled: true,
            hide_in_games: true,
            selected: "main",
            ..Situation::default()
        };
        assert_eq!(decide(&base), Desired::Show("main"));
        assert_eq!(
            decide(&Situation {
                enabled: false,
                ..base
            }),
            Desired::Clear
        );
        assert_eq!(
            decide(&Situation {
                game_active: true,
                scheduled: Some("work"),
                ..base
            }),
            Desired::Clear
        );
        assert_eq!(
            decide(&Situation {
                game_active: true,
                hide_in_games: false,
                ..base
            }),
            Desired::Show("main")
        );
        assert_eq!(
            decide(&Situation {
                idle: true,
                idle_preset: Some("away"),
                scheduled: Some("work"),
                ..base
            }),
            Desired::Show("away")
        );
        assert_eq!(decide(&Situation { idle: true, ..base }), Desired::Clear);
        assert_eq!(
            decide(&Situation {
                scheduled: Some("work"),
                ..base
            }),
            Desired::Show("work")
        );
    }

    #[test]
    fn next_preset_wraps() {
        let presets = vec![
            Preset {
                id: "a".into(),
                ..Preset::default()
            },
            Preset {
                id: "b".into(),
                ..Preset::default()
            },
        ];
        assert_eq!(next_preset_id(&presets, "a"), Some("b"));
        assert_eq!(next_preset_id(&presets, "b"), Some("a"));
        assert_eq!(next_preset_id(&presets, "gone"), Some("a"));
        assert_eq!(next_preset_id(&[], "a"), None);
    }

    #[test]
    fn widget_card_reads_the_activity() {
        let a = json!({
            "name": "Тестовая игра",
            "details": " Уровень 3 ",
            "state": "",
            "timestamps": { "start": 100 }
        });
        let c = widget_card(&a, "Eclipse Custom", "Eclipse");
        assert_eq!(c.title, "Тестовая игра");
        assert_eq!(c.details.as_deref(), Some("Уровень 3"));
        assert_eq!(c.state, None);
        assert_eq!((c.start, c.end), (Some(100), None));
        assert_eq!(
            widget_card(&json!({}), "Eclipse Custom", "x").title,
            "Eclipse Custom"
        );
    }

    #[test]
    fn clock_format() {
        assert_eq!(format_clock(0), "0:00");
        assert_eq!(format_clock(65), "1:05");
        assert_eq!(format_clock(3600 + 2 * 60 + 3), "1:02:03");
    }
}

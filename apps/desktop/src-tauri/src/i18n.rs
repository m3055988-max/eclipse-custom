//! Strings shown by the native side (tray menu, notifications).
//! UI strings live in the frontend (`src/lib/i18n/*.json`).

use ec_core::settings::Language;

#[derive(Debug, Clone, Copy)]
pub enum Key {
    Open,
    Pause,
    Resume,
    Quit,
    HintTitle,
    HintBody,
}

pub fn tr(lang: Language, key: Key) -> &'static str {
    match (lang, key) {
        (Language::Ru, Key::Open) => "Открыть Eclipse Custom",
        (Language::Ru, Key::Pause) => "Приостановить эффекты",
        (Language::Ru, Key::Resume) => "Возобновить эффекты",
        (Language::En, Key::Pause) => "Pause effects",
        (Language::En, Key::Resume) => "Resume effects",
        (Language::Ru, Key::Quit) => "Выход",
        (Language::Ru, Key::HintTitle) => "Eclipse Custom работает в трее",
        (Language::Ru, Key::HintBody) => {
            "Эффекты продолжают работать. Откройте окно щелчком по значку в трее, а выйти можно через его меню."
        }
        (Language::En, Key::Open) => "Open Eclipse Custom",
        (Language::En, Key::Quit) => "Quit",
        (Language::En, Key::HintTitle) => "Eclipse Custom is in the tray",
        (Language::En, Key::HintBody) => {
            "Effects keep running. Click the tray icon to open the window; quit from its menu."
        }
    }
}

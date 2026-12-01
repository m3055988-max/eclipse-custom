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
    DiscordMenu,
    DiscordShow,
    DiscordVarEffectsOn,
    DiscordVarEffectsPaused,
    DiscordVarEffectsOff,
    DiscordVarWindowsCursors,
    DockStart,
    DockOpenNew,
    DockPin,
    DockUnpin,
    DockCloseWindow,
    DockCloseAll,
    DockSettings,
    DockDownloads,
    DockRecycleBin,
    UpdateTitle,
    UpdateBody,
}

pub fn tr(lang: Language, key: Key) -> &'static str {
    match (lang, key) {
        (Language::Ru, Key::Open) => "Открыть Eclipse Custom",
        (Language::Ru, Key::DiscordMenu) => "Discord",
        (Language::Ru, Key::DockStart) => "Пуск",
        (Language::Ru, Key::DockDownloads) => "Загрузки",
        (Language::Ru, Key::DockRecycleBin) => "Корзина",
        (Language::En, Key::DockDownloads) => "Downloads",
        (Language::Ru, Key::UpdateTitle) => "Доступно обновление Eclipse Custom",
        (Language::Ru, Key::UpdateBody) => "Версия {version}. Установить можно в «Настройках».",
        (Language::En, Key::UpdateTitle) => "Eclipse Custom update available",
        (Language::En, Key::UpdateBody) => "Version {version}. Install it from Settings.",
        (Language::En, Key::DockRecycleBin) => "Recycle Bin",
        (Language::Ru, Key::DockOpenNew) => "Открыть новое окно",
        (Language::Ru, Key::DockPin) => "Закрепить в доке",
        (Language::Ru, Key::DockUnpin) => "Открепить от дока",
        (Language::Ru, Key::DockCloseWindow) => "Закрыть окно",
        (Language::Ru, Key::DockCloseAll) => "Закрыть все окна ({n})",
        (Language::Ru, Key::DockSettings) => "Настройки дока",
        (Language::En, Key::DockStart) => "Start",
        (Language::En, Key::DockOpenNew) => "Open new window",
        (Language::En, Key::DockPin) => "Pin to dock",
        (Language::En, Key::DockUnpin) => "Unpin from dock",
        (Language::En, Key::DockCloseWindow) => "Close window",
        (Language::En, Key::DockCloseAll) => "Close all windows ({n})",
        (Language::En, Key::DockSettings) => "Dock settings",
        (Language::Ru, Key::DiscordShow) => "Показывать статус в Discord",
        (Language::Ru, Key::DiscordVarEffectsOn) => "работают",
        (Language::Ru, Key::DiscordVarEffectsPaused) => "на паузе",
        (Language::Ru, Key::DiscordVarEffectsOff) => "выключены",
        (Language::Ru, Key::DiscordVarWindowsCursors) => "курсоры Windows",
        (Language::En, Key::DiscordMenu) => "Discord",
        (Language::En, Key::DiscordShow) => "Show status in Discord",
        (Language::En, Key::DiscordVarEffectsOn) => "running",
        (Language::En, Key::DiscordVarEffectsPaused) => "paused",
        (Language::En, Key::DiscordVarEffectsOff) => "off",
        (Language::En, Key::DiscordVarWindowsCursors) => "Windows cursors",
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

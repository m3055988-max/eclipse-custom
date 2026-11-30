# Архитектура

## Процессы

Eclipse Custom — один процесс `eclipse-custom.exe`:

```
eclipse-custom.exe
├─ UI (WebView2, Svelte)  ⇄  Tauri commands / events  ⇄  Core (Rust)
│                                                      ├─ Settings        — ec-core::settings        [срез 1 ✔]
│                                                      ├─ Tray, autostart, single instance            [срез 1 ✔]
│                                                      ├─ Governor (FPS, «Нагрузка», пауза)          [срез 2 ✔] ec-core::governor + src-tauri/governor.rs
│                                                      ├─ System watcher (поток Win32)               [срез 2 ✔] ec-win
│                                                      ├─ Hotkey Ctrl+Alt+E                           [срез 2 ✔]
│                                                      ├─ State Journal (бэкап и откат твиков)        [срез 4–5]
│                                                      ├─ Overlay engine (DComp + D2D, по монитору)   [срез 3]
│                                                      └─ Cursor service                              [срез 4]
└─ Tray icon
```

- Главное окно создаётся скрытым и показывается фронтендом после первой отрисовки, без белой вспышки.
- При закрытии окна (по умолчанию) окно **уничтожается** вместе с WebView2, процесс остаётся в трее. `RunEvent::ExitRequested` без кода отменяется; явный выход (`app.exit(0)` из меню трея) проходит.
- Повторный запуск exe фокусирует уже запущенный экземпляр (`tauri-plugin-single-instance`).
- Автозапуск: `tauri-plugin-autostart` пишет в `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` с аргументом `--minimized`. Источник истины — реестр; при старте значение в настройках синхронизируется с ним.

## Хранение данных

| Что | Где |
|---|---|
| Настройки | `%APPDATA%\EclipseCustom\settings.json` |
| Битые настройки (если были) | `%APPDATA%\EclipseCustom\settings.corrupt-<unix-время>.json` |
| Бэкапы системных значений | `%APPDATA%\EclipseCustom\backups\` (срез 4) |
| Контент-пакеты | `%APPDATA%\EclipseCustom\packs\` (срез 4) |

### Настройки (`crates/ec-core/src/settings.rs`)

- JSON в camelCase, поле `schemaVersion`; миграции применяются при загрузке по шагам.
- Неизвестные поля игнорируются (совместимость с более новыми версиями).
- Невалидное значение поля сбрасывается к умолчанию **только для этого поля**.
- Файл, который не является JSON-объектом, переименовывается, а не удаляется.
- Запись атомарная: `settings.json.tmp` → `sync_all` → `rename`.

### Команды UI → Core

| Команда | Что делает |
|---|---|
| `get_settings` | Текущие настройки |
| `update_settings(settings)` | Сохраняет настройки (кроме `autostart` и `schemaVersion`), обновляет язык меню трея |
| `set_autostart(enabled)` | Включает/выключает автозапуск, возвращает фактическое состояние |
| `app_info` | Версия и папка данных |
| `get_governor_status` | Текущее состояние: работают/пауза + причина, FPS, плотность, активна ли горячая клавиша |
| `set_effects_paused(paused)` | Ручная пауза (то же, что пункт трея и Ctrl+Alt+E) |
| `list_window_processes` | Имена exe приложений с видимыми окнами — подсказки для списков исключений |

Событие `governor-status` (Core → UI) приходит при каждом изменении состояния.

## Governor (срез 2)

```
ec-win watcher thread ──SystemSignals (событие или тик 1 с)──▶ governor::on_signals
settings (правила) ─────────────────────────────────────────▶ evaluate() ─▶ Debouncer ─▶ GovernorStatus ─▶ emit + (срез 3) оверлеи
трей / Ctrl+Alt+E / кнопка «Главной» ─▶ set_effects_paused ─▶┘
```

- **Сигналы** (`ec-win`): процесс активного окна, «окно закрывает весь монитор», блокировка сеанса, дисплей выключен, энергосбережение.
  - Смена активного окна — `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`.
  - Блокировка — `WTSRegisterSessionNotification`; дисплей — `RegisterPowerSettingNotification(GUID_CONSOLE_DISPLAY_STATE)`.
  - Полноэкранность — `SHQueryUserNotificationState` (эксклюзивный D3D, презентация) или геометрия окна против `rcMonitor`; развёрнутое окно с заголовком не считается полноэкранным; рабочий стол и панель задач исключены.
  - Энергосбережение — `GetSystemPowerStatus().SystemStatusFlag`.
- **Решение** (`ec-core::governor::evaluate`): приоритет причин — ручная → блокировка → дисплей → «всегда пауза» → полноэкранное (с учётом «никогда не паузить») → энергосбережение.
- **Debouncer**: пауза мгновенно, возобновление после 2 с непрерывного «можно работать»; ручное снятие паузы — сразу.
- Права администратора не нужны: имя процесса читается через `PROCESS_QUERY_LIMITED_INFORMATION`.

## Фронтенд (`apps/desktop/src`)

- `lib/i18n` — словари `ru.json` / `en.json`, функция `t()` реактивна к смене языка. Фолбэк: язык → русский → ключ.
- `lib/settings` — общее состояние настроек; вне Tauri (обычный браузер) работает в памяти для разработки UI.
- `lib/components` — Sidebar, Card, SettingRow, Toggle (`role="switch"`), Segmented (`role="radiogroup"`, стрелки).
- `pages` — Главная, Настройки, Поддержать и заглушки модулей.
- «Уменьшить движение»: `data-motion="reduce"` на `<html>` отключает анимации; режим «Как в Windows» следует `prefers-reduced-motion`.

## Безопасность

- CSP запрещает внешние скрипты, шрифты и запросы; Inter встроен в сборку.
- Capabilities окна: только `core:default`, `show`, `set-focus`.

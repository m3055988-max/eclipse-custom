# Архитектура

## Процессы

Eclipse Custom — один процесс `eclipse-custom.exe`:

```
eclipse-custom.exe
├─ UI (WebView2, Svelte)  ⇄  Tauri commands / events  ⇄  Core (Rust)
│                                                      ├─ Settings        — ec-core::settings        [срез 1 ✔]
│                                                      ├─ Tray, autostart, single instance            [срез 1 ✔]
│                                                      ├─ Governor (FPS, «Нагрузка», пауза)          [срез 2]
│                                                      ├─ Fullscreen watcher                          [срез 2]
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

## Фронтенд (`apps/desktop/src`)

- `lib/i18n` — словари `ru.json` / `en.json`, функция `t()` реактивна к смене языка. Фолбэк: язык → русский → ключ.
- `lib/settings` — общее состояние настроек; вне Tauri (обычный браузер) работает в памяти для разработки UI.
- `lib/components` — Sidebar, Card, SettingRow, Toggle (`role="switch"`), Segmented (`role="radiogroup"`, стрелки).
- `pages` — Главная, Настройки, Поддержать и заглушки модулей.
- «Уменьшить движение»: `data-motion="reduce"` на `<html>` отключает анимации; режим «Как в Windows» следует `prefers-reduced-motion`.

## Безопасность

- CSP запрещает внешние скрипты, шрифты и запросы; Inter встроен в сборку.
- Capabilities окна: только `core:default`, `show`, `set-focus`.

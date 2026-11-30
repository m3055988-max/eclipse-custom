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
│                                                      ├─ Overlay engine (DComp + D2D, по монитору)   [срез 3 ✔] ec-overlay + ec-core::particles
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

## Сезонные эффекты (срез 3)

```
settings (сезон, плотность, ветер…) ─┐
GovernorStatus (работают/пауза)  ─────┴─▶ overlay::sync ─▶ OverlayConfig ─mpsc─▶ поток ec-overlay
```

- **Симуляция** (`ec-core::particles`, без Windows и GPU): `Field` на монитор, частицы с глубиной (размер, скорость, прозрачность), покачивание, ветер, перенос по горизонтали, ограничение шага `dt ≤ 0,1 с`. Число частиц = база на мегапиксель × плотность «Нагрузки» × пользовательская плотность, не больше 2500 на монитор. Сугроб — столбцы по 6 px над `rcWork.bottom`, сглаживание и таяние, потолок 22 px.
- **Сезон**: `SeasonChoice::Auto` берёт месяц из `GetLocalTime` (проверка раз в 2 с), иначе — выбранный сезон.
- **Рендер** (`ec-overlay`, отдельный поток):
  - окно `WS_POPUP` на каждый монитор, `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` — клики проходят насквозь, окно не получает фокус и не видно в Alt+Tab;
  - D3D11 (GPU или WARP) → D2D `ID2D1DeviceContext3` → композиционный свопчейн (premultiplied alpha, flip sequential) → DirectComposition visual;
  - атлас из 8 спрайтов 64×64 рисуется процедурно при создании устройства; кадр — один `DrawSpriteBatch`;
  - темп кадров — `std::thread::sleep` (таймер высокого разрешения), `Present(0)`;
  - раз в 2 с: пересчёт мониторов (пересоздание при изменении), месяц, повторное `HWND_TOPMOST`;
  - ошибка рендера (потеря устройства) → все ресурсы пересоздаются;
  - **пауза или выключение** → окна и GPU-ресурсы уничтожаются, поток блокируется на канале; симуляция сохраняется.
- Ручная проверка без приложения: `cargo run -p ec-overlay --example demo --release -- winter 10` (`EC_OVERLAY_SOFTWARE=1` — WARP).

## Курсоры (срез 4)

- **Модель** (`ec-core::cursors`): 17 ролей схемы Windows (`Arrow`, `Hand`, `IBeam`, `Wait`…), `manifest.json` набора (id-slug, имя RU/EN, категории, лицензия, роль → файл) с проверкой: только известные роли, только имена файлов `.cur/.ani` без путей, обязателен `Arrow`. Разбор `install.inf` (`[Strings]`, ключи `pointer`, `link`, `busy`…, включая историческое `unavailiable`).
- **Журнал** (`ec-core::journal`, `%APPDATA%\EclipseCustom\backups\journal.json`): см. ADR-0035. Область `cursors` = 19 значений схемы + `CursorBaseSize` + `Accessibility\CursorSize`.
- **Реестр** (`ec-win::cursors`): чтение/запись/удаление значений HKCU (`REG_SZ`, `REG_EXPAND_SZ`, `REG_DWORD`), `SPI_SETCURSORS`.
- **Сервис** (`src-tauri/src/cursors.rs`): встроенные наборы — ресурсы приложения `cursors/` (из `content/cursors`), установленные и импортированные — `%LOCALAPPDATA%\EclipseCustom\cursors`. Команды `list_cursor_sets`, `apply_cursor_set`, `set_cursor_size`, `restore_cursors`, `import_cursor_set` — асинхронные (рассылка `SPI_SETCURSORS` может ждать чужие окна). Порядок применения: журнал → сохранить журнал → реестр → `SPI_SETCURSORS` → настройки.
- **Сезонная смена**: поток проверяет каждые 10 минут и после изменения настроек; сезон — тот же, что у «Эффектов».
- **След** (`ec-core::trail` + оверлей): частицы рождаются вдоль пути курсора (шаг 9 px, ≤ 8 за кадр, ≤ 300 всего, скачок > 400 px игнорируется), живут 0,35–0,9 с; позиция — `GetCursorPos` в физических пикселях; у частиц есть цветовой оттенок (радуга, искры, звёзды).
- **Генерация наборов**: `cargo run -p cursor-gen --release` перезаписывает `content/cursors/*` и превью `apps/desktop/public/cursors/*.png`. Тест в `ec-win` загружает каждый курсор через `LoadImageW` в 32 и 64 px.

## Обслуживание и надёжность (срез 5)

- **Сессии** (`ec-core::session`, `src-tauri/src/session.rs`): `%APPDATA%\EclipseCustom\session.json` — флаг «работает», счётчик сбоев подряд, 10 последних запусков. Чистый конец: `RunEvent::Exit` (выход из меню трея, `--quit`) и `WM_ENDSESSION` от наблюдателя. Безопасный режим — `PauseReason::SafeMode` в governor (после ручной паузы по приоритету), снимается кнопкой на «Главной».
- **Лог** (`src-tauri/src/logger.rs` + `ec-core::diagnostics::LogFile`): крейт `log`, свои модули — уровень info, зависимости — warn; паники через panic hook; ошибки системных команд логируются.
- **Диагностика**: версия Windows (HKLM, только чтение), число ядер, история запусков, статус эффектов, настройки, журнал, 300 строк лога; `redact` заменяет профиль (в т. ч. JSON-экранированный) и имя пользователя без учёта регистра.
- **«Сбросить всё»**: `maintenance::reset_all`, порядок — ADR-0044.
- **Значок нагрузки**: `ec-win::usage` суммирует CPU-время и private bytes дерева процессов приложения (Toolhelp + `GetProcessTimes`/`GetProcessMemoryInfo`); опрос раз в 2 с только пока открыта «Главная».
- **Команды**: `get_startup_info`, `leave_safe_mode`, `reset_all`, `export_diagnostics`, `get_resource_usage`.

## Фундамент для новых модулей (E1)

- **Миграции настроек** (`ec-core::settings`): `SCHEMA_VERSION` + `MIGRATIONS: &[(u32, fn)]`; `migrate()` применяет недостающие шаги по порядку и возвращает `{from, to}`; неизвестные поля — `Settings::extra` (`#[serde(flatten)]`), их и версию схемы не перезаписывает и `update_settings`. Тест проверяет, что шаги идут подряд и заканчиваются на `SCHEMA_VERSION`.
- **Карантин модулей** (`ec-core::session::Module`): `set_active()` пишется в `session.json` до запуска рискованного кода; на старте после сбоя активные модули получают +1, на 2 — карантин; `release()` снимает. Оверлей выключается при карантине в `overlay::sync`. Команды `release_module`, `get_startup_info` (поля `quarantined`, `newlyQuarantined`).
- **Версии Windows** (`ec-core::platform`, `ec_win::os_build`): `support(feature, build)` → `supported` / `unverified` / `tooOld`; команда `get_platform_info`.

## Discord Rich Presence (E2)

```
settings.discord ─┐   ec-win: idle_seconds, local_weekday_minute
governor (игра) ──┼─▶ discord::sync ─▶ presence::decide ─▶ presence::activity(JSON)
переменные ───────┘                                   │
 ({season} {effects} {cursors} {season_image})        ▼
                                  ec-discord::PresenceClient (поток) ─▶ \.\pipe\discord-ipc-0..9
```

- **Модель** (`ec-core::presence`): пресет (тип, две строки, картинки, таймер, группа, ≤ 2 https-кнопки), `validate()` → ошибки по полям, `render()` переменных, `activity()` → JSON для `SET_ACTIVITY` (пустые поля опускаются, ≤ 128 символов), расписание с правилами через полночь, `decide()` (ADR-0058).
- **Протокол** (`ec-discord::protocol`): кадр `[op u32 LE][len u32 LE][JSON]`, handshake `{v:1, client_id}`, `SET_ACTIVITY` с `pid` и `nonce`, ping; тесты на фейковом канале.
- **Сервис** (`src-tauri/src/discord.rs`): `DiscordService` в состоянии приложения, событие `discord-status` → UI, модуль `Module::Discord` в карантине сбоев, очистка статуса при выходе и «Сбросить всё».
- **Application ID**: встроенный `BUILTIN_APP_ID` или свой из настроек (17–20 цифр). Без ID статус «нужен Application ID», подключения нет.

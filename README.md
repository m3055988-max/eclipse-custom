# Eclipse Custom

**RU** · [EN](#english)

Бесплатный и лёгкий набор для оформления рабочего стола Windows 11: сезонные эффекты, курсоры, док в стиле macOS со своим «Пуском», стекло окон и статус в Discord. Без рекламы, без телеметрии, без платных функций.

## Возможности

- **Сезонные эффекты** — снег с сугробом, лепестки, светлячки, листья; клики проходят насквозь, в играх эффекты на паузе.
- **Курсоры** — свои наборы, импорт `.cur`/`.ani` с `install.inf`, размер, след за курсором, смена по сезону.
- **Док** — вместо панели задач: закреплённые и запущенные программы, превью окон, папки, часы, перетаскивание, несколько мониторов.
- **«Пуск»** со стеклом — по клавише Win или из дока: поиск, все программы, питание.
- **Стекло окон** — Mica и Acrylic для Проводника и выбранных программ.
- **Discord** — Rich Presence через официальный RPC (пресеты, расписание, «Отошёл») и виджет на рабочем столе.
- **Всё обратимо** — каждое изменение системы записывается в журнал; «Сбросить всё» и удаление программы возвращают Windows как было.

Что нового — в [CHANGELOG.md](CHANGELOG.md).

## Установка

1. Скачайте `EclipseCustom_<версия>_x64-setup.exe` со страницы [Releases](https://github.com/m3055988-max/eclipse-custom/releases/latest).
2. (Необязательно) сверьте контрольную сумму с файлом `.sha256`:
   ```powershell
   Get-FileHash .\EclipseCustom_0.1.0_x64-setup.exe -Algorithm SHA256
   ```
3. Запустите установщик. Он пока не подписан сертификатом, поэтому SmartScreen может показать «Система Windows защитила ваш компьютер» — нажмите «Подробнее → Выполнить в любом случае».

Нужна Windows 11 22H2 или новее, x64. Права администратора не нужны.

**Где программа:** значок в трее (при скрытой панели задач — пункт «Открыть Eclipse Custom» в контекстном меню дока или значок Eclipse в «Пуске»).
**Удаление:** «Параметры → Приложения → Eclipse Custom → Удалить». Курсоры, панель задач и автозапуск возвращаются; галочка «Удалить данные приложения» стирает настройки и логи.
**Обновления:** «Настройки → Обновления» (по умолчанию выключены).

## Приватность

Программа ничего не отправляет о вас. Сеть используется только для проверки обновлений (если включена) и локального подключения к Discord на этом же компьютере. Токены Discord не запрашиваются и не хранятся.

## Сборка

Нужны: Windows 11 22H2+, [Rust](https://rustup.rs) (stable, MSVC), Node.js LTS, Visual Studio Build Tools с набором «Разработка классических приложений на C++».

```powershell
cd apps/desktop
npm install
npm run tauri dev               # режим разработки
npx tauri build --no-bundle     # release-exe без установщика
npm run tauri build             # установщик NSIS в target/release/bundle/nsis
                                # нужен ключ подписи обновлений: $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~/.tauri/eclipse-custom.key -Raw
```

Проверки: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run check`, `npm run lint`, `npm test`.

Документация: [архитектура](docs/ARCHITECTURE.md), [решения](docs/DECISIONS.md), [QA-чеклист](docs/QA_CHECKLIST.md), [производительность](docs/PERF.md), [роадмап](docs/ROADMAP.md), [как выпустить версию](docs/RELEASING.md).

Лицензия: GPL-3.0-or-later. Сторонние компоненты — [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

---

## English

A free, lightweight desktop customization suite for Windows 11: seasonal effects, cursors, a macOS-style dock with its own Start launcher, window glass, and Discord status. No ads, no telemetry, no paywalls.

**Features:** seasonal overlay effects that pause in games · cursor sets with trails and `install.inf` import · a dock that replaces the taskbar (window previews, folders, clock, multi-monitor) · a glass Start launcher on the Win key · Mica/Acrylic for Explorer and chosen apps · Discord Rich Presence via the official local RPC plus a desktop widget · every system change is journaled and undone by "Reset everything" and by uninstalling.

**Install:** download `EclipseCustom_<version>_x64-setup.exe` from [Releases](https://github.com/m3055988-max/eclipse-custom/releases/latest) and check it against the `.sha256` file. The installer is not code-signed yet, so SmartScreen may warn: "More info → Run anyway". Requires Windows 11 22H2+ (x64), no admin rights. Updates are opt-in (Settings → Updates).

**Privacy:** nothing about you is sent anywhere. Network use is limited to the opt-in update check and the local Discord connection. No Discord tokens are requested or stored.

The UI is in Russian and English; project docs in `docs/` are in Russian. Build commands are listed above. License: GPL-3.0-or-later.

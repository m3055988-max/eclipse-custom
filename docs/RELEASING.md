# Как выпустить версию

## Один раз

1. **Секрет для подписи обновлений.** GitHub → репозиторий → Settings → Secrets and variables → Actions → New repository secret:
   - `TAURI_SIGNING_PRIVATE_KEY` — содержимое файла `%USERPROFILE%\.tauri\eclipse-custom.key` целиком.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — не нужен: ключ без пароля.

   Открытая часть ключа уже лежит в `apps/desktop/src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). **Потеря ключа = установленные копии больше не примут обновления**, поэтому держите резервную копию файла ключа вне компьютера. В репозиторий ключ не попадает никогда.
2. (Позже) подпись кода через SignPath — убирает предупреждение SmartScreen. Нужна заявка владельца проекта.

## Каждый выпуск

1. Ветка `feature/release-X.Y.Z` от `main`.
2. Версия в трёх местах, одинаковая:
   - `Cargo.toml` → `[workspace.package] version`
   - `apps/desktop/package.json` → `version` (и `npm install` для `package-lock.json`)
   - `apps/desktop/src-tauri/tauri.conf.json` → `version`
3. `CHANGELOG.md`: раздел `## [X.Y.Z] — …` сверху. Его текст станет описанием релиза.
4. Проверки: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, в `apps/desktop` — `npm run check`, `npm run lint`, `npm test`. Пройти разделы `docs/QA_CHECKLIST.md`, которых касались изменения.
5. PR → слить в `main`.
6. Тег на коммит в `main`:
   ```powershell
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```
7. Workflow **Release** собирает установщик и создаёт **черновик** релиза: `EclipseCustom_X.Y.Z_x64-setup.exe`, `.sha256`, `latest.json`. Если тег не совпадает с версией или нет секрета — сборка падает с понятной ошибкой.
8. Скачать установщик из черновика, поставить поверх прошлой версии на чистой машине или виртуалке: запуск, док, «Пуск», удаление с откатом.
9. Опубликовать черновик (Publish release). Только после этого установленные копии с включённой проверкой увидят обновление (`releases/latest/download/latest.json`).

## Если что-то пошло не так

- **Сломанный релиз опубликован**: снять публикацию (вернуть в черновик) — `latest.json` перестанет отдаваться, обновления остановятся. Исправление выпускать новой версией, теги не переиспользовать.
- **Локальная сборка установщика** (`npm run tauri build`) требует `$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~/.tauri/eclipse-custom.key -Raw`. Для проверки без установщика — `npx tauri build --no-bundle`.
- **Локальный exe показывает старую версию** (свойства файла, `--webview-exe-version`): cargo не перезапустил скрипт сборки после смены версии. `cargo clean -p eclipse-custom --release` и собрать заново. CI всегда собирает с нуля.

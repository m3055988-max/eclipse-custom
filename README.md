# Eclipse Custom

**RU** · [EN](#english)

Бесплатный и лёгкий набор для оформления рабочего стола Windows 11: сезонные эффекты, курсоры, живые обои, док и многое другое. Без рекламы, без телеметрии, без платных функций.

> Статус: ранняя разработка (MVP v0.1). См. [docs/ROADMAP.md](docs/ROADMAP.md).

## Сборка

Нужны: Windows 11 22H2+, [Rust](https://rustup.rs) (stable, MSVC), Node.js LTS, Visual Studio Build Tools с набором «Разработка классических приложений на C++».

```powershell
cd apps/desktop
npm install
npm run tauri dev      # запуск в режиме разработки
npm run tauri build    # установщик NSIS в target/release/bundle/nsis (удаление откатывает все изменения системы)
                       # нужен ключ подписи обновлений: $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~/.tauri/eclipse-custom.key -Raw
```

Проверки: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run check`, `npm run lint`, `npm test`.

Документация: [архитектура](docs/ARCHITECTURE.md), [решения](docs/DECISIONS.md), [QA-чеклист](docs/QA_CHECKLIST.md), [производительность](docs/PERF.md).

Лицензия: GPL-3.0-or-later.

---

## English

A free, lightweight desktop customization suite for Windows 11: seasonal effects, cursors, live wallpapers, a dock, and more. No ads, no telemetry, no paywalls.

> Status: early development (MVP v0.1). The UI is in Russian and English; project docs in `docs/` are in Russian.

Build requirements and commands are listed above. License: GPL-3.0-or-later.

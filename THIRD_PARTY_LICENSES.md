# Сторонние компоненты и лицензии

Прямые зависимости, которые попадают в сборку. Полный автоматический отчёт по всем транзитивным зависимостям (cargo-about + license-checker) будет добавлен в срезе 6 вместе с установщиком.

| Компонент | Назначение | Лицензия |
|---|---|---|
| [Tauri](https://tauri.app) 2 и плагины autostart, global-shortcut, notification, single-instance | Каркас приложения | MIT или Apache-2.0 |
| [serde](https://serde.rs), serde_json | Сериализация настроек | MIT или Apache-2.0 |
| [thiserror](https://github.com/dtolnay/thiserror) | Типы ошибок | MIT или Apache-2.0 |
| [windows](https://github.com/microsoft/windows-rs), windows-numerics | Win32, Direct2D, DirectComposition | MIT или Apache-2.0 |
| [Svelte](https://svelte.dev) 5 | UI-фреймворк | MIT |
| [@tauri-apps/api](https://github.com/tauri-apps/tauri) | Мост UI ↔ Rust | MIT или Apache-2.0 |
| [Lucide](https://lucide.dev) (`@lucide/svelte`) | Иконки | ISC |
| [Inter](https://rsms.me/inter/) (`@fontsource-variable/inter`) | Шрифт интерфейса | SIL Open Font License 1.1 |

Инструменты разработки (Vite, TypeScript, ESLint, Prettier, Vitest, svelte-check) в сборку не попадают.

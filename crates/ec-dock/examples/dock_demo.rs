//! `cargo run -p ec-dock --example dock_demo -- [seconds] [reserve]`: shows the
//! dock with the taskbar's pins. Without `reserve` nothing system-wide changes.

use ec_core::dock::{DockItem, DockSettings};
use ec_dock::{Dock, DockConfig, DockLabels};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let reserve = args.iter().any(|a| a == "reserve");
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    };
    let pinned = ec_win::apps::taskbar_pins()
        .into_iter()
        .map(|p| DockItem {
            name: ec_win::apps::display_name(&p),
            target: ec_win::apps::shortcut_target(&p).unwrap_or_default(),
            path: p,
        })
        .collect();
    let dock = Dock::spawn(Arc::new(|e| println!("event: {e:?}")));
    dock.update(DockConfig {
        settings: DockSettings {
            enabled: true,
            reserve_space: reserve,
            pinned,
            ..Default::default()
        },
        visible: true,
        hide_taskbar: false,
        labels: DockLabels {
            start: "Пуск".into(),
            open_new: "Открыть новое окно".into(),
            pin: "Закрепить в доке".into(),
            unpin: "Открепить от дока".into(),
            close_window: "Закрыть окно".into(),
            close_all: "Закрыть все окна ({n})".into(),
            settings: "Настройки дока".into(),
            open_app: "Открыть Eclipse Custom".into(),
            downloads: "Загрузки".into(),
            recycle_bin: "Корзина".into(),
            search: "Поиск программ".into(),
            all_apps: "Все приложения".into(),
            nothing_found: "Ничего не найдено".into(),
            shut_down: "Завершение работы".into(),
            restart: "Перезагрузка".into(),
            sign_out: "Выйти из системы".into(),
        },
    });
    std::thread::sleep(std::time::Duration::from_secs(secs));
}

//! Read-only check of the dock's app queries on a real desktop:
//! `cargo run -p ec-win --example apps_probe`.

use ec_win::apps;
use std::collections::HashMap;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

fn main() {
    // SAFETY: COM for this thread only.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    println!("taskbar auto-hide: {}", apps::taskbar_autohide());
    println!("-- taskbar pins");
    for lnk in apps::taskbar_pins() {
        let icon = apps::icon(&lnk, 64).map(|i| format!("{}x{}", i.width, i.height));
        println!(
            "{:<28} target={:?} icon={:?}",
            apps::display_name(&lnk),
            apps::shortcut_target(&lnk),
            icon
        );
    }
    println!("-- running");
    let mut names = HashMap::new();
    let start = std::time::Instant::now();
    let running = apps::running_apps(&mut names);
    let first = start.elapsed();
    let start = std::time::Instant::now();
    let _ = apps::running_apps(&mut names);
    let cached = start.elapsed();
    for app in &running {
        let icon = apps::icon(&app.path, 64).map(|i| format!("{}x{}", i.width, i.height));
        println!(
            "{:<28} windows={} icon={:?} key={}",
            app.name,
            app.windows.len(),
            icon,
            app.key
        );
    }
    println!("scan: first {first:?}, cached {cached:?}");
}

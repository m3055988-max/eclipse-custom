//! Manual check of the overlay without the app:
//! `cargo run -p ec-overlay --example demo -- winter 10`
//! Arguments: season (auto|winter|spring|summer|autumn) and seconds to run.

#[cfg(windows)]
fn main() {
    use ec_core::seasons::SeasonChoice;
    use ec_overlay::{Overlay, OverlayConfig};

    let mut args = std::env::args().skip(1);
    let season = match args.next().as_deref() {
        Some("winter") => SeasonChoice::Winter,
        Some("spring") => SeasonChoice::Spring,
        Some("summer") => SeasonChoice::Summer,
        Some("autumn") => SeasonChoice::Autumn,
        _ => SeasonChoice::Auto,
    };
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(10);

    let overlay = Overlay::spawn();
    overlay.update(OverlayConfig {
        enabled: true,
        running: true,
        season,
        fps: 30,
        density: 0.75,
        speed: 1.0,
        wind: 0.0,
        size: 1.0,
        accumulation: true,
        software_rendering: std::env::var("EC_OVERLAY_SOFTWARE").is_ok(),
        trail: ec_core::settings::TrailStyle::Stars,
    });
    std::thread::sleep(std::time::Duration::from_secs(seconds));
}

#[cfg(not(windows))]
fn main() {}

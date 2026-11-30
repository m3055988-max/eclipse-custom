//! Seasonal overlay: one click-through, always-on-top window per monitor,
//! rendered with DirectComposition + Direct2D sprite batches.
//!
//! The overlay runs on its own thread and is driven by [`OverlayConfig`]
//! updates. While effects are off or paused, every window and GPU resource is
//! released and the thread blocks on its channel, so a paused overlay costs
//! nothing.

#![cfg(windows)]

mod atlas;
mod graphics;
mod monitors;
mod thread;

use ec_core::seasons::SeasonChoice;
use ec_core::settings::TrailStyle;
use std::sync::mpsc::{channel, Sender};

/// Everything the overlay needs to know; sent as a whole on every change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayConfig {
    /// The user turned seasonal effects on.
    pub enabled: bool,
    /// The governor allows effects to run right now.
    pub running: bool,
    pub season: SeasonChoice,
    pub fps: u32,
    /// Governor density × user density, e.g. 0.75.
    pub density: f32,
    pub speed: f32,
    /// −1 … 1.
    pub wind: f32,
    pub size: f32,
    pub accumulation: bool,
    /// Render on the CPU (WARP) instead of the GPU: far less memory, more CPU.
    pub software_rendering: bool,
    /// Cursor trail; works even when seasonal effects are off.
    pub trail: TrailStyle,
}

impl OverlayConfig {
    /// Seasonal particles are shown.
    fn seasonal_visible(&self) -> bool {
        self.enabled && self.density > 0.0
    }

    /// Anything at all is shown (otherwise windows and GPU are released).
    pub fn visible(&self) -> bool {
        self.running && (self.seasonal_visible() || self.trail != TrailStyle::None)
    }
}

/// Handle to the overlay thread. Dropping it stops the thread.
pub struct Overlay {
    tx: Sender<OverlayConfig>,
}

impl Overlay {
    pub fn spawn() -> Self {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("ec-overlay".into())
            .spawn(move || thread::run(rx))
            .expect("failed to spawn overlay thread");
        Self { tx }
    }

    pub fn update(&self, config: OverlayConfig) {
        let _ = self.tx.send(config);
    }
}

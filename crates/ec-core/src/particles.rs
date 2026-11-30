//! Platform-independent particle simulation for the seasonal overlays.
//!
//! The renderer only reads [`Field::particles`] and [`Field::pile`]; all motion
//! lives here so it can be tested without a GPU.

use crate::seasons::Season;

/// Sprite in the renderer's atlas. Order matches the atlas cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sprite {
    Snow,
    PetalPink,
    PetalWhite,
    LeafOrange,
    LeafRed,
    LeafYellow,
    Firefly,
    /// Solid soft white used for the snow pile columns.
    Pile,
    /// Five-pointed star (cursor trail).
    Star,
}

impl Sprite {
    pub const COUNT: usize = 9;

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Effect parameters after combining user settings and the governor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldParams {
    pub season: Season,
    /// Count multiplier (governor density × user density), e.g. 0.75.
    pub density: f32,
    /// Speed multiplier, 1.0 = natural.
    pub speed: f32,
    /// Horizontal wind, −1 (left) … 1 (right).
    pub wind: f32,
    /// Size multiplier, 1.0 = natural.
    pub size: f32,
    /// Winter only: snow builds up on the floor.
    pub accumulation: bool,
}

impl Default for FieldParams {
    fn default() -> Self {
        Self {
            season: Season::Winter,
            density: 1.0,
            speed: 1.0,
            wind: 0.0,
            size: 1.0,
            accumulation: true,
        }
    }
}

/// Drawing area of one monitor in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub width: f32,
    pub height: f32,
    /// Y of the ground (top of the taskbar, or the bottom edge if it auto-hides).
    pub floor: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    /// Center position in pixels.
    pub x: f32,
    pub y: f32,
    /// 0.3 (far) … 1.0 (near): scales size, speed and opacity.
    pub depth: f32,
    pub vx: f32,
    pub vy: f32,
    pub rotation: f32,
    pub spin: f32,
    pub phase: f32,
    /// Diameter in pixels.
    pub size: f32,
    pub opacity: f32,
    pub sprite: Sprite,
    /// Colour multiplied with the sprite (white = unchanged).
    pub tint: [f32; 3],
}

/// Width of one snow pile column in pixels.
pub const PILE_COLUMN: f32 = 6.0;
/// Maximum pile height in pixels; it never covers more of the taskbar area.
pub const PILE_MAX: f32 = 22.0;

/// Accumulated snow along the floor, one height per column.
#[derive(Debug, Clone, Default)]
pub struct SnowPile {
    heights: Vec<f32>,
}

impl SnowPile {
    fn resize(&mut self, width: f32) {
        let columns = (width / PILE_COLUMN).ceil().max(1.0) as usize;
        self.heights.resize(columns, 0.0);
    }

    pub fn heights(&self) -> &[f32] {
        &self.heights
    }

    pub fn height_at(&self, x: f32) -> f32 {
        let i = (x / PILE_COLUMN).floor();
        if i < 0.0 {
            return 0.0;
        }
        self.heights.get(i as usize).copied().unwrap_or(0.0)
    }

    pub fn max_height(&self) -> f32 {
        self.heights.iter().copied().fold(0.0, f32::max)
    }

    fn add(&mut self, x: f32, amount: f32) {
        let i = (x / PILE_COLUMN).floor();
        if i >= 0.0 {
            if let Some(h) = self.heights.get_mut(i as usize) {
                *h = (*h + amount).min(PILE_MAX);
            }
        }
    }

    /// Smooths neighbouring columns and melts the pile. Melting speeds up with
    /// height so the pile settles at a modest level instead of growing forever.
    fn update(&mut self, dt: f32, fast_melt: bool) {
        let n = self.heights.len();
        if n == 0 {
            return;
        }
        let k = (4.0 * dt).min(0.25);
        let old = self.heights.clone();
        for i in 0..n {
            let left = old[i.saturating_sub(1)];
            let right = old[(i + 1).min(n - 1)];
            let smoothed = old[i] + k * (left + right - 2.0 * old[i]);
            let melt = if fast_melt {
                6.0
            } else {
                0.03 + 0.012 * smoothed
            };
            self.heights[i] = (smoothed - melt * dt).clamp(0.0, PILE_MAX);
        }
    }
}

/// Small deterministic xorshift RNG (no dependency, reproducible tests).
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

/// Particles per megapixel at density 1.0.
fn base_density(season: Season) -> f32 {
    match season {
        Season::Winter => 180.0,
        Season::Spring => 40.0,
        Season::Summer => 30.0,
        Season::Autumn => 32.0,
    }
}

/// Hard cap per monitor so a 4K screen at 200 % density stays cheap.
pub const MAX_PARTICLES: usize = 2500;

pub fn target_count(season: Season, bounds: Bounds, density: f32) -> usize {
    let megapixels = (bounds.width * bounds.height / 1_000_000.0).max(0.0);
    let n = (base_density(season) * megapixels * density.max(0.0)).round() as usize;
    n.min(MAX_PARTICLES)
}

/// Longest simulated step; a long stall (sleep, pause) must not teleport particles.
pub const MAX_DT: f32 = 0.1;

const MARGIN: f32 = 40.0;

pub struct Field {
    params: FieldParams,
    bounds: Bounds,
    particles: Vec<Particle>,
    pile: SnowPile,
    rng: Rng,
    time: f32,
}

impl Field {
    pub fn new(bounds: Bounds, params: FieldParams, seed: u64) -> Self {
        let mut field = Self {
            params,
            bounds,
            particles: Vec::new(),
            pile: SnowPile::default(),
            rng: Rng::new(seed),
            time: 0.0,
        };
        field.pile.resize(bounds.width);
        field.fill(true);
        field
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    pub fn pile(&self) -> &SnowPile {
        &self.pile
    }

    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    pub fn params(&self) -> FieldParams {
        self.params
    }

    pub fn set_params(&mut self, params: FieldParams) {
        let season_changed = params.season != self.params.season;
        let size_changed = params.size != self.params.size;
        self.params = params;
        if season_changed || size_changed {
            // New sprites and sizes: start over with particles spread over the screen.
            self.particles.clear();
            self.fill(true);
        } else {
            self.fill(false);
        }
    }

    pub fn set_bounds(&mut self, bounds: Bounds) {
        if bounds == self.bounds {
            return;
        }
        self.bounds = bounds;
        self.pile = SnowPile::default();
        self.pile.resize(bounds.width);
        self.particles.clear();
        self.fill(true);
    }

    /// Adds or removes particles to match the target count. New ones start
    /// anywhere on screen (`scatter`) or just above the top edge.
    fn fill(&mut self, scatter: bool) {
        let target = target_count(self.params.season, self.bounds, self.params.density);
        self.particles.truncate(target);
        while self.particles.len() < target {
            let p = self.spawn(scatter);
            self.particles.push(p);
        }
    }

    fn spawn(&mut self, scatter: bool) -> Particle {
        let FieldParams { season, size, .. } = self.params;
        let Bounds { width, floor, .. } = self.bounds;
        let rng = &mut self.rng;
        let depth = rng.range(0.3, 1.0);
        let x = rng.range(-MARGIN, width + MARGIN);
        let y = if scatter {
            rng.range(-MARGIN, floor)
        } else {
            -MARGIN - rng.range(0.0, floor * 0.15)
        };
        let phase = rng.range(0.0, std::f32::consts::TAU);

        let (sprite, diameter, vy, spin, opacity) = match season {
            Season::Winter => (
                Sprite::Snow,
                rng.range(3.0, 9.0),
                rng.range(30.0, 90.0),
                0.0,
                0.95,
            ),
            Season::Spring => {
                let sprite = if rng.f32() < 0.7 {
                    Sprite::PetalPink
                } else {
                    Sprite::PetalWhite
                };
                (
                    sprite,
                    rng.range(10.0, 16.0),
                    rng.range(35.0, 75.0),
                    rng.range(-2.0, 2.0),
                    0.9,
                )
            }
            Season::Autumn => {
                let sprite = match rng.f32() {
                    r if r < 0.45 => Sprite::LeafOrange,
                    r if r < 0.75 => Sprite::LeafRed,
                    _ => Sprite::LeafYellow,
                };
                (
                    sprite,
                    rng.range(14.0, 24.0),
                    rng.range(45.0, 100.0),
                    rng.range(-1.5, 1.5),
                    0.95,
                )
            }
            Season::Summer => (Sprite::Firefly, rng.range(14.0, 22.0), 0.0, 0.0, 0.0),
        };

        let mut p = Particle {
            x,
            y,
            depth,
            vx: 0.0,
            vy: vy * depth,
            rotation: rng.range(0.0, std::f32::consts::TAU),
            spin,
            phase,
            size: diameter * size * (0.5 + 0.5 * depth),
            opacity: opacity * (0.45 + 0.55 * depth),
            sprite,
            tint: [1.0, 1.0, 1.0],
        };
        if season == Season::Summer {
            // Fireflies hover in the lower two thirds of the screen.
            p.y = rng.range(floor * 0.35, floor - 10.0);
            p.vx = rng.range(-15.0, 15.0);
            p.vy = rng.range(-10.0, 10.0);
        }
        p
    }

    /// Advances the simulation by `dt` seconds (clamped to [`MAX_DT`]).
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, MAX_DT);
        self.time += dt;
        let FieldParams {
            season,
            speed,
            wind,
            accumulation,
            ..
        } = self.params;
        let Bounds { width, floor, .. } = self.bounds;
        let time = self.time;
        let piling = season == Season::Winter && accumulation;

        let mut landed: Vec<(f32, f32)> = Vec::new();
        let mut respawn: Vec<usize> = Vec::new();

        for (i, p) in self.particles.iter_mut().enumerate() {
            if season == Season::Summer {
                // Gentle random walk with a soft pull back into the band.
                let wander = (time * 0.7 + p.phase).sin() * 12.0;
                let ax = wander + wind * 20.0;
                let ay = (time * 0.9 + p.phase * 1.7).cos() * 10.0;
                p.vx = (p.vx + ax * dt).clamp(-25.0, 25.0);
                p.vy = (p.vy + ay * dt).clamp(-18.0, 18.0);
                let top = floor * 0.3;
                if p.y < top {
                    p.vy = p.vy.abs();
                } else if p.y > floor - 8.0 {
                    p.vy = -p.vy.abs();
                }
                p.x += p.vx * speed * dt;
                p.y += p.vy * speed * dt;
                let blink = (time * 1.6 + p.phase).sin().max(0.0);
                p.opacity = (0.15 + 0.85 * blink * blink) * (0.5 + 0.5 * p.depth);
            } else {
                let sway_amp = match season {
                    Season::Winter => 14.0,
                    Season::Spring => 30.0,
                    _ => 40.0,
                };
                let sway = (time * 1.1 + p.phase).sin() * sway_amp * p.depth;
                p.vx = sway + wind * 70.0 * p.depth;
                p.x += p.vx * speed * dt;
                p.y += p.vy * speed * dt;
                p.rotation += p.spin * speed * dt;

                let ground = floor - if piling { 0.0 } else { -MARGIN };
                let surface = if piling {
                    ground - self.pile.height_at(p.x)
                } else {
                    ground
                };
                if p.y + p.size * 0.5 >= surface {
                    if piling && p.x >= 0.0 && p.x < width {
                        landed.push((p.x, p.size));
                    }
                    respawn.push(i);
                }
            }

            // Wrap horizontally so wind never empties the screen.
            if p.x < -MARGIN {
                p.x += width + 2.0 * MARGIN;
            } else if p.x > width + MARGIN {
                p.x -= width + 2.0 * MARGIN;
            }
        }

        for (x, size) in landed {
            // Stylized volume: about 0.04 flakes land per column per second,
            // so each adds ~5 px. With the melt rate above the pile is visible
            // (~6 px) after ~40 s and settles near 11–16 px, below PILE_MAX.
            self.pile.add(x, 1.2 * size);
        }
        for i in respawn {
            let p = self.spawn(false);
            self.particles[i] = p;
        }
        self.pile.update(dt, !piling);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: Bounds = Bounds {
        width: 1920.0,
        height: 1080.0,
        floor: 1032.0,
    };

    fn params(season: Season) -> FieldParams {
        FieldParams {
            season,
            ..FieldParams::default()
        }
    }

    fn run(field: &mut Field, seconds: f32) {
        let steps = (seconds * 30.0) as usize;
        for _ in 0..steps {
            field.step(1.0 / 30.0);
        }
    }

    #[test]
    fn target_count_scales_with_area_and_density() {
        assert_eq!(target_count(Season::Winter, FULL_HD, 1.0), 373);
        assert_eq!(target_count(Season::Winter, FULL_HD, 0.5), 187);
        assert_eq!(target_count(Season::Winter, FULL_HD, 0.0), 0);
        let huge = Bounds {
            width: 7680.0,
            height: 4320.0,
            floor: 4320.0,
        };
        assert_eq!(target_count(Season::Winter, huge, 2.0), MAX_PARTICLES);
    }

    #[test]
    fn new_field_is_filled_and_scattered() {
        let field = Field::new(FULL_HD, params(Season::Winter), 7);
        assert_eq!(field.particles().len(), 373);
        let below_half = field
            .particles()
            .iter()
            .filter(|p| p.y > FULL_HD.floor / 2.0)
            .count();
        assert!(below_half > 100, "particles should start spread out");
    }

    #[test]
    fn count_stays_constant_while_running() {
        for season in [
            Season::Winter,
            Season::Spring,
            Season::Summer,
            Season::Autumn,
        ] {
            let mut field = Field::new(FULL_HD, params(season), 1);
            let n = field.particles().len();
            run(&mut field, 20.0);
            assert_eq!(field.particles().len(), n, "{season:?}");
        }
    }

    #[test]
    fn particles_stay_within_horizontal_margins() {
        let mut field = Field::new(
            FULL_HD,
            FieldParams {
                wind: 1.0,
                ..params(Season::Autumn)
            },
            3,
        );
        run(&mut field, 30.0);
        for p in field.particles() {
            assert!(p.x >= -MARGIN - 1.0 && p.x <= FULL_HD.width + MARGIN + 1.0);
        }
    }

    #[test]
    fn falling_particles_never_go_below_floor() {
        let mut field = Field::new(FULL_HD, params(Season::Spring), 5);
        for _ in 0..600 {
            field.step(1.0 / 30.0);
            for p in field.particles() {
                assert!(p.y <= FULL_HD.floor + MARGIN + p.size);
            }
        }
    }

    #[test]
    fn fireflies_hover_in_lower_band() {
        let mut field = Field::new(FULL_HD, params(Season::Summer), 9);
        run(&mut field, 30.0);
        for p in field.particles() {
            assert!(p.y > FULL_HD.floor * 0.2 && p.y < FULL_HD.floor + 5.0);
            assert!((0.0..=1.0).contains(&p.opacity));
        }
    }

    #[test]
    fn wind_moves_particles_sideways() {
        let mut field = Field::new(
            FULL_HD,
            FieldParams {
                wind: 1.0,
                ..params(Season::Winter)
            },
            11,
        );
        field.step(MAX_DT);
        let mean_vx: f32 =
            field.particles().iter().map(|p| p.vx).sum::<f32>() / field.particles().len() as f32;
        assert!(mean_vx > 20.0);
    }

    #[test]
    fn snow_piles_up_but_stays_capped() {
        let mut field = Field::new(FULL_HD, params(Season::Winter), 2);
        run(&mut field, 60.0);
        let max = field.pile().max_height();
        assert!(
            max > 4.0,
            "pile should be visible after a minute, got {max}"
        );
        assert!(max <= PILE_MAX);
        // Long run: settles below the cap instead of growing forever.
        run(&mut field, 600.0);
        let mean = field.pile().heights().iter().sum::<f32>() / field.pile().heights().len() as f32;
        assert!(mean > 6.0 && mean < PILE_MAX, "mean pile {mean}");
    }

    #[test]
    fn pile_melts_without_accumulation_or_outside_winter() {
        let mut field = Field::new(FULL_HD, params(Season::Winter), 2);
        run(&mut field, 60.0);
        assert!(field.pile().max_height() > 1.0);
        field.set_params(params(Season::Spring));
        run(&mut field, 5.0);
        assert_eq!(field.pile().max_height(), 0.0);
    }

    #[test]
    fn no_pile_when_accumulation_disabled() {
        let mut field = Field::new(
            FULL_HD,
            FieldParams {
                accumulation: false,
                ..params(Season::Winter)
            },
            2,
        );
        run(&mut field, 30.0);
        assert_eq!(field.pile().max_height(), 0.0);
    }

    #[test]
    fn density_change_adjusts_count_without_reset() {
        let mut field = Field::new(FULL_HD, params(Season::Winter), 4);
        let first = field.particles()[0];
        field.set_params(FieldParams {
            density: 0.5,
            ..params(Season::Winter)
        });
        assert_eq!(field.particles().len(), 187);
        assert_eq!(field.particles()[0], first, "existing particles are kept");
    }

    #[test]
    fn season_change_swaps_sprites() {
        let mut field = Field::new(FULL_HD, params(Season::Winter), 4);
        field.set_params(params(Season::Autumn));
        assert!(field.particles().iter().all(|p| matches!(
            p.sprite,
            Sprite::LeafOrange | Sprite::LeafRed | Sprite::LeafYellow
        )));
    }

    #[test]
    fn huge_time_step_is_clamped() {
        let mut field = Field::new(FULL_HD, params(Season::Winter), 6);
        let before: Vec<f32> = field.particles().iter().map(|p| p.y).collect();
        field.step(10.0);
        for (p, y0) in field.particles().iter().zip(before) {
            // Max fall speed 90 px/s × 0.1 s, or respawned at the top.
            assert!(p.y - y0 <= 9.5 || p.y < 0.0);
        }
    }

    #[test]
    fn same_seed_gives_same_simulation() {
        let mut a = Field::new(FULL_HD, params(Season::Spring), 42);
        let mut b = Field::new(FULL_HD, params(Season::Spring), 42);
        run(&mut a, 3.0);
        run(&mut b, 3.0);
        assert_eq!(a.particles(), b.particles());
    }

    #[test]
    fn rng_is_uniform_enough() {
        let mut rng = Rng::new(123);
        let n = 10_000;
        let mean: f32 = (0..n).map(|_| rng.f32()).sum::<f32>() / n as f32;
        assert!((mean - 0.5).abs() < 0.02);
        assert!((0..n).map(|_| rng.f32()).all(|v| (0.0..1.0).contains(&v)));
    }
}

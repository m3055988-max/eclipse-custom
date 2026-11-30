//! Cursor trail: short-lived particles emitted along the pointer's path.

use crate::particles::{Particle, Rng, Sprite};
use crate::seasons::Season;

/// Resolved trail look (the settings' `Season` style becomes `Season(..)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrailKind {
    Season(Season),
    Sparks,
    Rainbow,
    Stars,
}

/// Distance in pixels the cursor must travel per emitted particle.
const SPACING: f32 = 9.0;
/// At most this many particles per frame, so a flick doesn't flood the screen.
const MAX_SPAWN_PER_STEP: usize = 8;
pub const MAX_TRAIL: usize = 300;
/// A jump longer than this (teleport, other monitor) emits nothing.
const MAX_JUMP: f32 = 400.0;

#[derive(Debug, Clone, Copy)]
struct Life {
    age: f32,
    life: f32,
    base_opacity: f32,
    base_size: f32,
}

pub struct Trail {
    particles: Vec<Particle>,
    lives: Vec<Life>,
    last: Option<(f32, f32)>,
    carry: f32,
    hue: f32,
    rng: Rng,
}

/// HSV (h in 0..1, s = v = 1) to RGB.
fn hue_rgb(h: f32) -> [f32; 3] {
    let h6 = (h.fract() + 1.0).fract() * 6.0;
    let x = 1.0 - (h6 % 2.0 - 1.0).abs();
    match h6 as u32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        4 => [x, 0.0, 1.0],
        _ => [1.0, 0.0, x],
    }
}

impl Trail {
    pub fn new(seed: u64) -> Self {
        Self {
            particles: Vec::new(),
            lives: Vec::new(),
            last: None,
            carry: 0.0,
            hue: 0.0,
            rng: Rng::new(seed),
        }
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    fn spawn(&mut self, x: f32, y: f32, kind: TrailKind, size: f32) {
        if self.particles.len() >= MAX_TRAIL {
            return;
        }
        let rng = &mut self.rng;
        let angle = rng.range(0.0, std::f32::consts::TAU);
        let speed = rng.range(10.0, 45.0);
        let (sprite, diameter, tint, life) = match kind {
            TrailKind::Sparks => (
                Sprite::Firefly,
                rng.range(10.0, 16.0),
                [1.0, rng.range(0.55, 0.8), 0.25],
                rng.range(0.35, 0.6),
            ),
            TrailKind::Rainbow => {
                self.hue = (self.hue + 0.015).fract();
                (
                    Sprite::Snow,
                    rng.range(7.0, 11.0),
                    hue_rgb(self.hue),
                    rng.range(0.5, 0.8),
                )
            }
            TrailKind::Stars => (
                Sprite::Star,
                rng.range(12.0, 20.0),
                [1.0, rng.range(0.85, 1.0), rng.range(0.55, 0.9)],
                rng.range(0.5, 0.9),
            ),
            TrailKind::Season(season) => {
                let sprite = match season {
                    Season::Winter => Sprite::Snow,
                    Season::Spring => Sprite::PetalPink,
                    Season::Summer => Sprite::Firefly,
                    Season::Autumn => Sprite::LeafOrange,
                };
                (
                    sprite,
                    rng.range(7.0, 12.0),
                    [1.0, 1.0, 1.0],
                    rng.range(0.5, 0.9),
                )
            }
        };
        let base_size = diameter * size;
        self.particles.push(Particle {
            x: x + rng.range(-3.0, 3.0),
            y: y + rng.range(-3.0, 3.0),
            depth: 1.0,
            vx: angle.cos() * speed,
            vy: angle.sin() * speed,
            rotation: rng.range(0.0, std::f32::consts::TAU),
            spin: rng.range(-3.0, 3.0),
            phase: 0.0,
            size: base_size,
            opacity: 1.0,
            sprite,
            tint,
        });
        self.lives.push(Life {
            age: 0.0,
            life,
            base_opacity: 0.95,
            base_size,
        });
    }

    /// Advances by `dt` seconds. `cursor` is the pointer position on this
    /// monitor (local pixels) or `None` when it is elsewhere.
    pub fn step(&mut self, dt: f32, cursor: Option<(f32, f32)>, kind: TrailKind, size: f32) {
        let dt = dt.clamp(0.0, 0.1);

        // Age and move existing particles; drop the dead ones.
        let mut i = 0;
        while i < self.particles.len() {
            let life = &mut self.lives[i];
            life.age += dt;
            if life.age >= life.life {
                self.particles.swap_remove(i);
                self.lives.swap_remove(i);
                continue;
            }
            let t = life.age / life.life;
            let p = &mut self.particles[i];
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vx *= 1.0 - 2.5 * dt;
            p.vy *= 1.0 - 2.5 * dt;
            if kind == TrailKind::Sparks {
                p.vy += 60.0 * dt;
            }
            p.rotation += p.spin * dt;
            p.opacity = life.base_opacity * (1.0 - t);
            p.size = life.base_size * (1.0 - 0.5 * t);
            i += 1;
        }

        // Emit along the path travelled since the last frame.
        match (self.last, cursor) {
            (Some((x0, y0)), Some((x1, y1))) => {
                let dist = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                if dist <= MAX_JUMP {
                    self.carry += dist;
                    let n = ((self.carry / SPACING) as usize).min(MAX_SPAWN_PER_STEP);
                    if n > 0 {
                        self.carry -= n as f32 * SPACING;
                        for k in 1..=n {
                            let f = k as f32 / n as f32;
                            self.spawn(x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, kind, size);
                        }
                    }
                    self.carry = self.carry.min(SPACING);
                } else {
                    self.carry = 0.0;
                }
            }
            _ => self.carry = 0.0,
        }
        self.last = cursor;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(trail: &mut Trail, kind: TrailKind, from: (f32, f32), to: (f32, f32)) {
        trail.step(1.0 / 30.0, Some(from), kind, 1.0);
        trail.step(1.0 / 30.0, Some(to), kind, 1.0);
    }

    #[test]
    fn standing_cursor_emits_nothing() {
        let mut t = Trail::new(1);
        for _ in 0..30 {
            t.step(1.0 / 30.0, Some((100.0, 100.0)), TrailKind::Sparks, 1.0);
        }
        assert!(t.is_empty());
    }

    #[test]
    fn movement_emits_along_the_path() {
        let mut t = Trail::new(1);
        moved(&mut t, TrailKind::Stars, (0.0, 0.0), (45.0, 0.0));
        assert_eq!(t.particles().len(), 5);
        assert!(t.particles().iter().all(|p| p.sprite == Sprite::Star));
        assert!(t.particles().iter().all(|p| p.x > 0.0 && p.x < 50.0));
    }

    #[test]
    fn fast_flick_is_capped_and_teleports_emit_nothing() {
        let mut t = Trail::new(1);
        moved(&mut t, TrailKind::Sparks, (0.0, 0.0), (300.0, 0.0));
        assert_eq!(t.particles().len(), MAX_SPAWN_PER_STEP);
        let mut t = Trail::new(1);
        moved(&mut t, TrailKind::Sparks, (0.0, 0.0), (2000.0, 0.0));
        assert!(t.is_empty());
    }

    #[test]
    fn particles_fade_and_die() {
        let mut t = Trail::new(2);
        moved(&mut t, TrailKind::Rainbow, (0.0, 0.0), (90.0, 0.0));
        let first: f32 = t.particles().iter().map(|p| p.opacity).sum();
        t.step(0.1, Some((90.0, 0.0)), TrailKind::Rainbow, 1.0);
        let later: f32 = t.particles().iter().map(|p| p.opacity).sum();
        assert!(later < first);
        for _ in 0..20 {
            t.step(0.1, None, TrailKind::Rainbow, 1.0);
        }
        assert!(t.is_empty(), "all particles die within a second");
    }

    #[test]
    fn rainbow_cycles_hue_and_season_uses_season_sprites() {
        let mut t = Trail::new(3);
        moved(&mut t, TrailKind::Rainbow, (0.0, 0.0), (90.0, 0.0));
        let tints: Vec<[f32; 3]> = t.particles().iter().map(|p| p.tint).collect();
        assert!(tints.windows(2).any(|w| w[0] != w[1]));

        let mut t = Trail::new(3);
        moved(
            &mut t,
            TrailKind::Season(Season::Autumn),
            (0.0, 0.0),
            (40.0, 0.0),
        );
        assert!(t.particles().iter().all(|p| p.sprite == Sprite::LeafOrange));
    }

    #[test]
    fn particle_count_is_bounded() {
        let mut t = Trail::new(4);
        let mut x = 0.0;
        for _ in 0..400 {
            let next = x + 80.0;
            t.step(0.001, Some((next, 0.0)), TrailKind::Stars, 1.0);
            x = next;
        }
        assert!(t.particles().len() <= MAX_TRAIL);
    }

    #[test]
    fn hue_wheel_is_well_formed() {
        assert_eq!(hue_rgb(0.0), [1.0, 0.0, 0.0]);
        for i in 0..60 {
            let c = hue_rgb(i as f32 / 60.0);
            assert!(c.iter().all(|v| (0.0..=1.0).contains(v)));
            assert!(c.contains(&1.0));
        }
    }
}

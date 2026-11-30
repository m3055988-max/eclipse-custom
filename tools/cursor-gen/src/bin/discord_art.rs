//! Rich Presence art for the Discord Developer Portal.
//!
//! `cargo run -p cursor-gen --release --bin discord_art` writes
//! `assets/discord/<key>.png` (1024 px, upload these under Rich Presence →
//! Art Assets with the same keys) and `apps/desktop/public/discord/<key>.png`
//! (256 px, used by the in-app preview).

use std::f32::consts::{PI, TAU};
use std::fs;
use std::path::Path;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path as SkPath, PathBuilder, Pixmap, Stroke,
    Transform,
};

const NAVY: [u8; 4] = [0x0E, 0x12, 0x20, 255];
const VOID: [u8; 4] = [0x07, 0x08, 0x0D, 255];
const CORONA: [u8; 4] = [0xFF, 0xB5, 0x47, 255];
const FLARE: [u8; 4] = [0xFF, 0x7A, 0x3D, 255];
const HALO: [u8; 4] = [0xFF, 0xE3, 0xA3, 255];

fn paint(c: [u8; 4]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(c[0], c[1], c[2], c[3]));
    p.anti_alias = true;
    p
}

fn circle(x: f32, y: f32, r: f32) -> SkPath {
    PathBuilder::from_circle(x, y, r).expect("circle")
}

fn rounded_square(size: f32, r: f32) -> SkPath {
    let mut pb = PathBuilder::new();
    pb.move_to(r, 0.0);
    pb.line_to(size - r, 0.0);
    pb.quad_to(size, 0.0, size, r);
    pb.line_to(size, size - r);
    pb.quad_to(size, size, size - r, size);
    pb.line_to(r, size);
    pb.quad_to(0.0, size, 0.0, size - r);
    pb.line_to(0.0, r);
    pb.quad_to(0.0, 0.0, r, 0.0);
    pb.close();
    pb.finish().expect("square")
}

fn stroke(w: f32) -> Stroke {
    Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// Every picture is drawn on a 100×100 design grid and scaled.
fn canvas(size: u32) -> (Pixmap, Transform) {
    let mut pm = Pixmap::new(size, size).expect("pixmap");
    let t = Transform::from_scale(size as f32 / 100.0, size as f32 / 100.0);
    pm.fill_path(
        &rounded_square(100.0, 22.0),
        &paint(NAVY),
        FillRule::Winding,
        t,
        None,
    );
    (pm, t)
}

fn logo(size: u32) -> Pixmap {
    let (mut pm, t) = canvas(size);
    pm.fill_path(
        &circle(50.0, 50.0, 30.0),
        &paint(CORONA),
        FillRule::Winding,
        t,
        None,
    );
    pm.fill_path(
        &circle(50.0, 50.0, 27.0),
        &paint(FLARE),
        FillRule::Winding,
        t,
        None,
    );
    pm.fill_path(
        &circle(52.6, 51.6, 26.6),
        &paint(VOID),
        FillRule::Winding,
        t,
        None,
    );
    pm.fill_path(
        &circle(71.0, 29.0, 5.5),
        &paint(HALO),
        FillRule::Winding,
        t,
        None,
    );
    pm
}

fn line(a: (f32, f32), b: (f32, f32)) -> SkPath {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.line_to(b.0, b.1);
    pb.finish().expect("line")
}

fn winter(size: u32) -> Pixmap {
    let (mut pm, t) = canvas(size);
    let white = paint([0xF2, 0xF6, 0xFF, 255]);
    for i in 0..6 {
        let a = i as f32 * TAU / 6.0 - PI / 2.0;
        let (s, c) = a.sin_cos();
        let tip = (50.0 + 32.0 * c, 50.0 + 32.0 * s);
        pm.stroke_path(&line((50.0, 50.0), tip), &white, &stroke(5.0), t, None);
        // Two small branches on each arm.
        for (d, len) in [(18.0, 9.0), (26.0, 6.0)] {
            let base = (50.0 + d * c, 50.0 + d * s);
            for side in [-1.0f32, 1.0] {
                let b = a + side * PI / 4.0;
                let end = (base.0 + len * b.cos(), base.1 + len * b.sin());
                pm.stroke_path(&line(base, end), &white, &stroke(4.0), t, None);
            }
        }
    }
    pm.fill_path(
        &circle(50.0, 50.0, 5.0),
        &paint(CORONA),
        FillRule::Winding,
        t,
        None,
    );
    pm
}

fn spring(size: u32) -> Pixmap {
    let (mut pm, t) = canvas(size);
    for i in 0..5 {
        let a = i as f32 * TAU / 5.0 - PI / 2.0;
        let (s, c) = a.sin_cos();
        pm.fill_path(
            &circle(50.0 + 17.0 * c, 50.0 + 17.0 * s, 15.0),
            &paint([0xF4, 0x9A, 0xB9, 255]),
            FillRule::Winding,
            t,
            None,
        );
        pm.fill_path(
            &circle(50.0 + 19.0 * c, 50.0 + 19.0 * s, 9.0),
            &paint([0xFF, 0xD6, 0xE4, 255]),
            FillRule::Winding,
            t,
            None,
        );
    }
    pm.fill_path(
        &circle(50.0, 50.0, 8.0),
        &paint(CORONA),
        FillRule::Winding,
        t,
        None,
    );
    pm
}

fn summer(size: u32) -> Pixmap {
    let (mut pm, t) = canvas(size);
    for i in 0..12 {
        let a = i as f32 * TAU / 12.0;
        let (s, c) = a.sin_cos();
        let (r0, r1) = if i % 2 == 0 {
            (26.0, 38.0)
        } else {
            (26.0, 33.0)
        };
        pm.stroke_path(
            &line(
                (50.0 + r0 * c, 50.0 + r0 * s),
                (50.0 + r1 * c, 50.0 + r1 * s),
            ),
            &paint(CORONA),
            &stroke(5.0),
            t,
            None,
        );
    }
    pm.fill_path(
        &circle(50.0, 50.0, 20.0),
        &paint(CORONA),
        FillRule::Winding,
        t,
        None,
    );
    pm.fill_path(
        &circle(46.0, 46.0, 9.0),
        &paint(HALO),
        FillRule::Winding,
        t,
        None,
    );
    pm
}

fn autumn(size: u32) -> Pixmap {
    let (mut pm, t) = canvas(size);
    let mut pb = PathBuilder::new();
    pb.move_to(50.0, 14.0);
    pb.cubic_to(80.0, 28.0, 82.0, 62.0, 50.0, 84.0);
    pb.cubic_to(18.0, 62.0, 20.0, 28.0, 50.0, 14.0);
    pb.close();
    let leaf = pb.finish().expect("leaf");
    let tilt = t.pre_rotate_at(-25.0, 50.0, 50.0);
    pm.fill_path(
        &leaf,
        &paint([0xE8, 0x87, 0x2E, 255]),
        FillRule::Winding,
        tilt,
        None,
    );
    pm.stroke_path(
        &line((50.0, 22.0), (50.0, 92.0)),
        &paint([0x9E, 0x4A, 0x16, 255]),
        &stroke(3.5),
        tilt,
        None,
    );
    for (y, dx) in [(40.0, 14.0), (55.0, 16.0), (70.0, 12.0)] {
        for side in [-1.0f32, 1.0] {
            pm.stroke_path(
                &line((50.0, y + 6.0), (50.0 + side * dx, y)),
                &paint([0x9E, 0x4A, 0x16, 255]),
                &stroke(2.5),
                tilt,
                None,
            );
        }
    }
    pm
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let portal = root.join("assets/discord");
    let preview = root.join("apps/desktop/public/discord");
    fs::create_dir_all(&portal).expect("portal dir");
    fs::create_dir_all(&preview).expect("preview dir");
    type Draw = fn(u32) -> Pixmap;
    let art: [(&str, Draw); 5] = [
        ("eclipse_logo", logo),
        ("season_winter", winter),
        ("season_spring", spring),
        ("season_summer", summer),
        ("season_autumn", autumn),
    ];
    for (key, draw) in art {
        fs::write(
            portal.join(format!("{key}.png")),
            draw(1024).encode_png().expect("png"),
        )
        .expect("write portal");
        fs::write(
            preview.join(format!("{key}.png")),
            draw(256).encode_png().expect("png"),
        )
        .expect("write preview");
        println!("generated {key}");
    }
}

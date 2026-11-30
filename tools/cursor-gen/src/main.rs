//! Generates the built-in cursor sets.
//!
//! `cargo run -p cursor-gen --release` writes
//! `content/cursors/<id>/` (cursor files + manifest.json) and
//! `apps/desktop/public/cursors/<id>.png` (preview). Outputs are committed;
//! re-run only after changing shapes or styles.
//!
//! Shapes are designed on a 32×32 grid and scaled to every size, so the
//! cursors stay sharp at any Windows pointer size and DPI.

mod formats;

use formats::{write_ani, write_cur, CursorImage};
use std::f32::consts::PI;
use std::fs;
use std::path::Path;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path as SkPath, PathBuilder, Pixmap, PixmapPaint,
    Stroke, Transform,
};

/// Sizes stored in every cursor (Windows picks by pointer size and DPI).
const SIZES: [u32; 6] = [32, 48, 64, 96, 128, 256];
/// Frames of the busy animation.
const SPIN_FRAMES: usize = 12;

#[derive(Clone, Copy)]
struct Style {
    id: &'static str,
    name_ru: &'static str,
    name_en: &'static str,
    categories: &'static [&'static str],
    fill: [u8; 4],
    outline: [u8; 4],
    /// Outline width on the 32 grid.
    outline_w: f32,
    accent: [u8; 4],
    shadow: bool,
    glow: Option<[u8; 4]>,
    /// Render on a 16×16 grid without anti-aliasing, then scale up.
    pixel: bool,
}

const STYLES: [Style; 6] = [
    Style {
        id: "eclipse",
        name_ru: "Затмение",
        name_en: "Eclipse",
        categories: &["simple"],
        fill: [0x0E, 0x12, 0x20, 255],
        outline: [0xFF, 0xB5, 0x47, 255],
        outline_w: 1.6,
        accent: [0xFF, 0xB5, 0x47, 255],
        shadow: true,
        glow: None,
        pixel: false,
    },
    Style {
        id: "snow",
        name_ru: "Снег",
        name_en: "Snow",
        categories: &["simple", "macLike"],
        fill: [255, 255, 255, 255],
        outline: [0x1A, 0x1F, 0x33, 255],
        outline_w: 1.4,
        accent: [0x6C, 0x8C, 0xFF, 255],
        shadow: true,
        glow: None,
        pixel: false,
    },
    Style {
        id: "minimal",
        name_ru: "Минимал",
        name_en: "Minimal",
        categories: &["simple"],
        fill: [0x12, 0x12, 0x12, 255],
        outline: [255, 255, 255, 255],
        outline_w: 1.2,
        accent: [255, 255, 255, 255],
        shadow: false,
        glow: None,
        pixel: false,
    },
    Style {
        id: "neon",
        name_ru: "Неон",
        name_en: "Neon",
        categories: &["neon"],
        fill: [0x0B, 0x0B, 0x14, 255],
        outline: [0x39, 0xF3, 0xFF, 255],
        outline_w: 1.4,
        accent: [0xFF, 0x4F, 0xD8, 255],
        shadow: false,
        glow: Some([0x39, 0xF3, 0xFF, 90]),
        pixel: false,
    },
    Style {
        id: "pixel",
        name_ru: "Пиксель",
        name_en: "Pixel",
        categories: &["pixel", "retro"],
        fill: [255, 255, 255, 255],
        outline: [0, 0, 0, 255],
        outline_w: 2.0,
        accent: [0xFF, 0x5C, 0x6C, 255],
        shadow: false,
        glow: None,
        pixel: true,
    },
    Style {
        id: "glass",
        name_ru: "Стекло",
        name_en: "Glass",
        categories: &["glass"],
        fill: [255, 255, 255, 110],
        // Dark translucent edge: white glass must also read on light windows.
        outline: [0x2A, 0x33, 0x55, 190],
        outline_w: 1.4,
        accent: [0x9F, 0xD8, 0xFF, 255],
        shadow: true,
        glow: None,
        pixel: false,
    },
];

/// Cursor shapes; `.0` = registry role name, `.1` = file stem.
const ROLES: [(&str, &str); 17] = [
    ("Arrow", "arrow"),
    ("Help", "help"),
    ("AppStarting", "working"),
    ("Wait", "busy"),
    ("Crosshair", "precision"),
    ("IBeam", "text"),
    ("NWPen", "handwriting"),
    ("No", "unavailable"),
    ("SizeNS", "vertical"),
    ("SizeWE", "horizontal"),
    ("SizeNWSE", "diagonal1"),
    ("SizeNESW", "diagonal2"),
    ("SizeAll", "move"),
    ("UpArrow", "alternate"),
    ("Hand", "link"),
    ("Pin", "pin"),
    ("Person", "person"),
];

fn color([r, g, b, a]: [u8; 4]) -> Color {
    Color::from_rgba8(r, g, b, a)
}

fn paint(c: [u8; 4], aa: bool) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color(c));
    p.anti_alias = aa;
    p
}

/// Fill paint: translucent fills replace the pixels below instead of
/// blending, so inner outlines of overlapping parts don't show through glass.
fn fill_paint(c: [u8; 4], aa: bool) -> Paint<'static> {
    let mut p = paint(c, aa);
    if c[3] < 255 {
        p.blend_mode = tiny_skia::BlendMode::Source;
    }
    p
}

fn polygon(points: &[(f32, f32)]) -> SkPath {
    let mut pb = PathBuilder::new();
    pb.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        pb.line_to(x, y);
    }
    pb.close();
    pb.finish().expect("valid polygon")
}

fn circle(x: f32, y: f32, r: f32) -> SkPath {
    PathBuilder::from_circle(x, y, r).expect("valid circle")
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> SkPath {
    // Four quarter arcs approximated with quads; fine at cursor sizes.
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish().expect("valid rect")
}

fn arrow_pointer() -> SkPath {
    polygon(&[
        (4.0, 2.0),
        (4.0, 24.0),
        (9.5, 19.0),
        (13.0, 27.5),
        (16.5, 26.0),
        (13.0, 18.5),
        (20.5, 18.5),
    ])
}

/// Horizontal double arrow centred on the origin, 24 units long.
fn double_arrow() -> SkPath {
    polygon(&[
        (-12.0, 0.0),
        (-6.0, -6.0),
        (-6.0, -2.5),
        (6.0, -2.5),
        (6.0, -6.0),
        (12.0, 0.0),
        (6.0, 6.0),
        (6.0, 2.5),
        (-6.0, 2.5),
        (-6.0, 6.0),
    ])
}

fn rotated_double_arrow(degrees: f32) -> SkPath {
    double_arrow()
        .transform(Transform::from_rotate(degrees).post_translate(16.0, 16.0))
        .expect("transform")
}

/// One drawable part of a cursor.
enum Part {
    /// Filled shape with an outline.
    Solid(SkPath),
    /// Stroked line drawn in fill colour over a wider outline stroke.
    Line(SkPath, f32),
    /// Filled shape in the accent colour with an outline.
    Accent(SkPath),
    /// Stroke in the fill colour on top of everything (glyph details).
    Detail(SkPath, f32),
    /// Busy ring: track plus a rotating arc at `phase` (0..1).
    Spinner {
        cx: f32,
        cy: f32,
        r: f32,
        w: f32,
        phase: f32,
    },
}

fn line(points: &[(f32, f32)]) -> SkPath {
    let mut pb = PathBuilder::new();
    pb.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        pb.line_to(x, y);
    }
    pb.finish().expect("valid line")
}

fn arc(cx: f32, cy: f32, r: f32, start: f32, sweep: f32) -> SkPath {
    let steps = 24;
    let pts: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let a = start + sweep * i as f32 / steps as f32;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect();
    line(&pts)
}

/// Parts and hotspot (32 grid) for a role. `phase` animates busy cursors.
fn shape(role: &str, phase: f32) -> (Vec<Part>, (f32, f32)) {
    let tip = (4.0, 2.0);
    let centre = (16.0, 16.0);
    match role {
        "Arrow" => (vec![Part::Solid(arrow_pointer())], tip),
        "Help" => {
            let q = {
                let mut pb = PathBuilder::new();
                pb.move_to(21.9, 22.0);
                pb.quad_to(21.9, 19.4, 24.2, 19.4);
                pb.quad_to(26.4, 19.4, 26.4, 21.4);
                pb.quad_to(26.4, 22.9, 24.3, 23.7);
                pb.line_to(24.3, 25.0);
                pb.finish().expect("question mark")
            };
            (
                vec![
                    Part::Solid(arrow_pointer()),
                    Part::Accent(circle(24.2, 23.6, 6.4)),
                    Part::Detail(q, 1.5),
                    Part::Detail(circle(24.3, 27.2, 0.45), 1.3),
                ],
                tip,
            )
        }
        "AppStarting" => (
            vec![
                Part::Solid(arrow_pointer()),
                Part::Spinner {
                    cx: 24.0,
                    cy: 24.0,
                    r: 4.6,
                    w: 2.2,
                    phase,
                },
            ],
            tip,
        ),
        "Wait" => (
            vec![Part::Spinner {
                cx: 16.0,
                cy: 16.0,
                r: 10.0,
                w: 3.6,
                phase,
            }],
            centre,
        ),
        "Crosshair" => (
            vec![
                Part::Line(line(&[(16.0, 3.0), (16.0, 12.5)]), 1.6),
                Part::Line(line(&[(16.0, 19.5), (16.0, 29.0)]), 1.6),
                Part::Line(line(&[(3.0, 16.0), (12.5, 16.0)]), 1.6),
                Part::Line(line(&[(19.5, 16.0), (29.0, 16.0)]), 1.6),
                Part::Accent(circle(16.0, 16.0, 1.4)),
            ],
            centre,
        ),
        "IBeam" => (
            vec![
                Part::Line(line(&[(16.0, 5.5), (16.0, 26.5)]), 1.8),
                Part::Line(
                    line(&[
                        (12.0, 4.5),
                        (14.5, 4.5),
                        (16.0, 5.5),
                        (17.5, 4.5),
                        (20.0, 4.5),
                    ]),
                    1.6,
                ),
                Part::Line(
                    line(&[
                        (12.0, 27.5),
                        (14.5, 27.5),
                        (16.0, 26.5),
                        (17.5, 27.5),
                        (20.0, 27.5),
                    ]),
                    1.6,
                ),
            ],
            centre,
        ),
        "NWPen" => (
            vec![
                Part::Solid(polygon(&[
                    (8.5, 19.5),
                    (20.5, 7.5),
                    (24.5, 11.5),
                    (12.5, 23.5),
                ])),
                Part::Accent(polygon(&[
                    (20.5, 7.5),
                    (23.0, 5.0),
                    (27.0, 9.0),
                    (24.5, 11.5),
                ])),
                Part::Solid(polygon(&[(3.5, 28.5), (8.5, 19.5), (12.5, 23.5)])),
            ],
            (3.5, 28.5),
        ),
        "No" => {
            let ring = {
                let mut pb = PathBuilder::new();
                pb.push_circle(16.0, 16.0, 11.5);
                pb.push_circle(16.0, 16.0, 8.0);
                pb.finish().expect("ring")
            };
            (
                vec![
                    Part::Solid(ring),
                    Part::Line(line(&[(10.0, 22.0), (22.0, 10.0)]), 3.0),
                ],
                centre,
            )
        }
        "SizeNS" => (vec![Part::Solid(rotated_double_arrow(90.0))], centre),
        "SizeWE" => (vec![Part::Solid(rotated_double_arrow(0.0))], centre),
        "SizeNWSE" => (vec![Part::Solid(rotated_double_arrow(45.0))], centre),
        "SizeNESW" => (vec![Part::Solid(rotated_double_arrow(-45.0))], centre),
        "SizeAll" => (
            vec![
                Part::Solid(rotated_double_arrow(0.0)),
                Part::Solid(rotated_double_arrow(90.0)),
            ],
            centre,
        ),
        "UpArrow" => (
            vec![Part::Solid(polygon(&[
                (16.0, 3.0),
                (24.0, 12.0),
                (19.0, 12.0),
                (19.0, 28.0),
                (13.0, 28.0),
                (13.0, 12.0),
                (8.0, 12.0),
            ]))],
            (16.0, 3.0),
        ),
        "Hand" => (
            vec![
                Part::Solid(rounded_rect(11.0, 2.0, 5.0, 17.0, 2.5)),
                Part::Solid(rounded_rect(16.0, 9.5, 4.5, 9.0, 2.2)),
                Part::Solid(rounded_rect(20.5, 11.0, 4.5, 8.0, 2.2)),
                Part::Solid(polygon(&[
                    (5.0, 16.0),
                    (8.0, 14.0),
                    (11.0, 17.0),
                    (11.0, 21.0),
                ])),
                Part::Solid(rounded_rect(8.0, 15.0, 18.0, 14.0, 5.0)),
            ],
            (13.5, 2.0),
        ),
        "Pin" => {
            let pin = {
                let mut pb = PathBuilder::new();
                pb.move_to(24.0, 30.0);
                pb.line_to(19.6, 22.5);
                pb.quad_to(18.0, 19.0, 20.0, 16.6);
                pb.quad_to(24.0, 13.0, 28.0, 16.6);
                pb.quad_to(30.0, 19.0, 28.4, 22.5);
                pb.close();
                pb.finish().expect("pin")
            };
            (
                vec![
                    Part::Solid(arrow_pointer()),
                    Part::Accent(pin),
                    Part::Detail(circle(24.0, 19.6, 0.9), 1.4),
                ],
                tip,
            )
        }
        "Person" => {
            let body = {
                let mut pb = PathBuilder::new();
                pb.move_to(18.0, 30.0);
                pb.quad_to(18.0, 23.5, 24.0, 23.5);
                pb.quad_to(30.0, 23.5, 30.0, 30.0);
                pb.close();
                pb.finish().expect("body")
            };
            (
                vec![
                    Part::Solid(arrow_pointer()),
                    Part::Accent(circle(24.0, 19.5, 3.0)),
                    Part::Accent(body),
                ],
                tip,
            )
        }
        other => panic!("unknown role {other}"),
    }
}

/// Renders a role at `size` px; returns premultiplied pixels and hotspot.
fn render(style: &Style, role: &str, size: u32, phase: f32) -> (Pixmap, (u16, u16)) {
    let (parts, hotspot) = shape(role, phase);
    let grid = if style.pixel { 16 } else { size };
    let scale = grid as f32 / 32.0;
    let aa = !style.pixel;
    let mut pm = Pixmap::new(grid, grid).expect("pixmap");
    let t = Transform::from_scale(scale, scale);

    let stroke = |w: f32| Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let ow = style.outline_w;

    // Shadow: two soft offset copies of all solid geometry.
    if style.shadow {
        for (dx, alpha) in [(1.0, 45u8), (1.8, 30u8)] {
            let st = t.pre_translate(dx * 0.6, dx);
            for part in &parts {
                match part {
                    Part::Solid(p) | Part::Accent(p) => {
                        pm.fill_path(p, &paint([0, 0, 0, alpha], aa), FillRule::EvenOdd, st, None);
                        pm.stroke_path(
                            p,
                            &paint([0, 0, 0, alpha], aa),
                            &stroke(ow * 2.0),
                            st,
                            None,
                        );
                    }
                    Part::Line(p, w) => {
                        pm.stroke_path(
                            p,
                            &paint([0, 0, 0, alpha], aa),
                            &stroke(w + ow * 2.0),
                            st,
                            None,
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    // Glow (neon): wide translucent outline under everything.
    if let Some(glow) = style.glow {
        for part in &parts {
            match part {
                Part::Solid(p) | Part::Accent(p) => {
                    pm.stroke_path(p, &paint(glow, aa), &stroke(ow * 5.0), t, None);
                }
                Part::Line(p, w) => {
                    pm.stroke_path(p, &paint(glow, aa), &stroke(w + ow * 5.0), t, None);
                }
                _ => {}
            }
        }
    }

    // Outlines first, fills on top: overlapping parts merge into one silhouette.
    for part in &parts {
        match part {
            Part::Solid(p) | Part::Accent(p) => {
                pm.stroke_path(p, &paint(style.outline, aa), &stroke(ow * 2.0), t, None);
            }
            Part::Line(p, w) => {
                pm.stroke_path(p, &paint(style.outline, aa), &stroke(w + ow * 2.0), t, None);
            }
            Part::Spinner { cx, cy, r, w, .. } => {
                let ring = circle(*cx, *cy, *r);
                pm.stroke_path(
                    &ring,
                    &paint(style.outline, aa),
                    &stroke(w + ow * 2.0),
                    t,
                    None,
                );
            }
            Part::Detail(..) => {}
        }
    }
    for part in &parts {
        match part {
            Part::Solid(p) => {
                pm.fill_path(p, &fill_paint(style.fill, aa), FillRule::EvenOdd, t, None);
            }
            Part::Accent(p) => {
                pm.fill_path(p, &paint(style.accent, aa), FillRule::EvenOdd, t, None);
            }
            Part::Line(p, w) => {
                pm.stroke_path(p, &fill_paint(style.fill, aa), &stroke(*w), t, None);
            }
            Part::Spinner {
                cx,
                cy,
                r,
                w,
                phase,
            } => {
                let track = circle(*cx, *cy, *r);
                pm.stroke_path(&track, &paint(style.fill, aa), &stroke(*w), t, None);
                let start = phase * 2.0 * PI - PI / 2.0;
                let a = arc(*cx, *cy, *r, start, PI * 0.6);
                pm.stroke_path(&a, &paint(style.accent, aa), &stroke(*w), t, None);
            }
            Part::Detail(p, w) => {
                pm.stroke_path(p, &paint(style.fill, aa), &stroke(*w), t, None);
            }
        }
    }

    let hs = |v: f32| {
        ((v / 32.0) * size as f32)
            .round()
            .clamp(0.0, size as f32 - 1.0) as u16
    };
    let hotspot = (hs(hotspot.0), hs(hotspot.1));

    if style.pixel {
        // Nearest-neighbour upscale keeps the chunky pixels.
        let mut big = Pixmap::new(size, size).expect("pixmap");
        let k = size as f32 / grid as f32;
        big.draw_pixmap(
            0,
            0,
            pm.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Nearest,
                ..PixmapPaint::default()
            },
            Transform::from_scale(k, k),
            None,
        );
        return (big, hotspot);
    }
    (pm, hotspot)
}

fn cursor_file(style: &Style, role: &str, phase: f32, animated: bool) -> Vec<u8> {
    // Animation frames skip 256 px: 12 frames of it would weigh ~200 KB per file.
    let sizes = if animated {
        &SIZES[..SIZES.len() - 1]
    } else {
        &SIZES[..]
    };
    let images: Vec<CursorImage> = sizes
        .iter()
        .map(|&size| {
            let (pm, hotspot) = render(style, role, size, phase);
            CursorImage {
                png: pm.encode_png().expect("png"),
                size,
                hotspot,
            }
        })
        .collect();
    write_cur(&images)
}

fn preview(style: &Style) -> Vec<u8> {
    let cell = 64u32;
    let roles = ["Arrow", "Hand", "IBeam", "Wait"];
    let mut pm = Pixmap::new(cell * roles.len() as u32, cell).expect("pixmap");
    for (i, role) in roles.iter().enumerate() {
        let (img, _) = render(style, role, cell, 0.15);
        pm.draw_pixmap(
            (i as u32 * cell) as i32,
            0,
            img.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    pm.encode_png().expect("png")
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = root.join("content/cursors");
    let previews = root.join("apps/desktop/public/cursors");
    fs::create_dir_all(&previews).expect("previews dir");

    for style in &STYLES {
        let dir = content.join(style.id);
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("clean set dir");
        }
        fs::create_dir_all(&dir).expect("set dir");
        let mut files = serde_json::Map::new();

        for (role, stem) in ROLES {
            let animated = matches!(role, "Wait" | "AppStarting");
            let (name, bytes) = if animated {
                let frames: Vec<Vec<u8>> = (0..SPIN_FRAMES)
                    .map(|f| cursor_file(style, role, f as f32 / SPIN_FRAMES as f32, true))
                    .collect();
                (format!("{stem}.ani"), write_ani(&frames, 4))
            } else {
                (format!("{stem}.cur"), cursor_file(style, role, 0.0, false))
            };
            fs::write(dir.join(&name), bytes).expect("write cursor");
            files.insert(role.to_string(), name.into());
        }

        let manifest = serde_json::json!({
            "id": style.id,
            "version": 1,
            "name": { "ru": style.name_ru, "en": style.name_en },
            "categories": style.categories,
            "author": "Eclipse Custom",
            "license": "GPL-3.0-or-later",
            "files": files,
        });
        fs::write(
            dir.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).expect("json") + "\n",
        )
        .expect("write manifest");
        fs::write(previews.join(format!("{}.png", style.id)), preview(style)).expect("preview");
        println!("generated {}", style.id);
    }
}

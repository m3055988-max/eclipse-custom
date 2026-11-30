//! Procedurally drawn sprite atlas ("soft realism" style, ADR-0030).
//!
//! One row of [`CELL`]-sized cells, in the order of [`Sprite`]. Drawn once
//! per graphics device with Direct2D, so the app ships no image assets.

use ec_core::particles::Sprite;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_RECT_U,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext3, ID2D1Factory1, ID2D1GradientStopCollection1,
    ID2D1PathGeometry1, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT,
    D2D1_COLOR_SPACE_SRGB, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::{Matrix3x2, Vector2};

/// Cell size in pixels.
pub const CELL: u32 = 64;

/// Source rectangle of a sprite inside the atlas.
pub fn source_rect(sprite: Sprite) -> D2D_RECT_U {
    let left = sprite.index() as u32 * CELL;
    D2D_RECT_U {
        left,
        top: 0,
        right: left + CELL,
        bottom: CELL,
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

fn hex(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let c = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    rgba(c(16), c(8), c(0), a)
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

const C: f32 = CELL as f32 / 2.0;

pub fn build(ctx: &ID2D1DeviceContext3, factory: &ID2D1Factory1) -> Result<ID2D1Bitmap1> {
    // SAFETY: plain Direct2D calls on resources owned by this thread.
    unsafe {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let size = D2D_SIZE_U {
            width: CELL * Sprite::COUNT as u32,
            height: CELL,
        };
        let atlas = ctx.CreateBitmap(size, None, 0, &props)?;

        ctx.SetTarget(&atlas);
        ctx.BeginDraw();
        ctx.Clear(Some(&rgba(0.0, 0.0, 0.0, 0.0)));

        let cell =
            |sprite: Sprite| Matrix3x2::translation(sprite.index() as f32 * CELL as f32, 0.0);

        // Snow: soft round flake.
        ctx.SetTransform(&cell(Sprite::Snow));
        let snow = radial(
            ctx,
            C,
            C,
            C - 2.0,
            &[
                (0.0, rgba(1.0, 1.0, 1.0, 1.0)),
                (0.45, rgba(1.0, 1.0, 1.0, 0.85)),
                (1.0, rgba(0.92, 0.96, 1.0, 0.0)),
            ],
        )?;
        ctx.FillEllipse(&ellipse(C, C, C - 2.0, C - 2.0), &snow);

        // Petals: teardrop with a soft gradient.
        let petal = teardrop(factory)?;
        for (sprite, light, dark) in [
            (Sprite::PetalPink, 0xFFD6E4, 0xF08AAE),
            (Sprite::PetalWhite, 0xFFFFFF, 0xF6D3DF),
        ] {
            ctx.SetTransform(&cell(sprite));
            let brush = radial(
                ctx,
                C,
                C * 0.7,
                C,
                &[(0.0, hex(light, 1.0)), (1.0, hex(dark, 1.0))],
            )?;
            ctx.FillGeometry(&petal, &brush, None::<&ID2D1Brush>);
        }

        // Leaves: pointed leaf shape with a darker midrib.
        let leaf = leaf_shape(factory)?;
        for (sprite, light, dark) in [
            (Sprite::LeafOrange, 0xF0A04B, 0xC25E1B),
            (Sprite::LeafRed, 0xD9573F, 0x8F2419),
            (Sprite::LeafYellow, 0xF2CC5B, 0xC2912A),
        ] {
            ctx.SetTransform(&cell(sprite));
            let brush = radial(
                ctx,
                C,
                C * 0.8,
                C,
                &[(0.0, hex(light, 1.0)), (1.0, hex(dark, 1.0))],
            )?;
            ctx.FillGeometry(&leaf, &brush, None::<&ID2D1Brush>);
            let rib = ctx.CreateSolidColorBrush(&hex(dark, 0.9), None)?;
            ctx.DrawLine(v(C, 10.0), v(C, 60.0), &rib, 1.6, None);
        }

        // Firefly: warm glow with a bright core.
        ctx.SetTransform(&cell(Sprite::Firefly));
        let glow = radial(
            ctx,
            C,
            C,
            C - 2.0,
            &[
                (0.0, rgba(1.0, 1.0, 0.8, 1.0)),
                (0.12, rgba(0.98, 1.0, 0.55, 0.95)),
                (0.4, rgba(0.85, 0.95, 0.35, 0.35)),
                (1.0, rgba(0.7, 0.9, 0.2, 0.0)),
            ],
        )?;
        ctx.FillEllipse(&ellipse(C, C, C - 2.0, C - 2.0), &glow);

        // Star (trail): five points, white core fading to warm gold; the
        // trail tints it per particle.
        ctx.SetTransform(&cell(Sprite::Star));
        let star = star_shape(factory)?;
        let star_brush = radial(
            ctx,
            C,
            C,
            C - 4.0,
            &[
                (0.0, rgba(1.0, 1.0, 1.0, 1.0)),
                (0.5, rgba(1.0, 0.95, 0.8, 1.0)),
                (1.0, rgba(1.0, 0.85, 0.5, 0.9)),
            ],
        )?;
        ctx.FillGeometry(&star, &star_brush, None::<&ID2D1Brush>);

        // Pile: white with a soft top edge, stretched into columns.
        ctx.SetTransform(&cell(Sprite::Pile));
        let stops = gradient(
            ctx,
            &[
                (0.0, rgba(1.0, 1.0, 1.0, 0.0)),
                (0.3, rgba(0.97, 0.98, 1.0, 0.9)),
                (1.0, rgba(0.93, 0.95, 1.0, 0.95)),
            ],
        )?;
        let pile = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: v(0.0, 0.0),
                endPoint: v(0.0, CELL as f32),
            },
            None,
            &stops,
        )?;
        ctx.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: CELL as f32,
                bottom: CELL as f32,
            },
            &pile,
        );

        ctx.SetTransform(&Matrix3x2::identity());
        ctx.EndDraw(None, None)?;
        ctx.SetTarget(None);
        Ok(atlas)
    }
}

fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: v(x, y),
        radiusX: rx,
        radiusY: ry,
    }
}

unsafe fn gradient(
    ctx: &ID2D1DeviceContext3,
    stops: &[(f32, D2D1_COLOR_F)],
) -> Result<ID2D1GradientStopCollection1> {
    let stops: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(position, color)| D2D1_GRADIENT_STOP { position, color })
        .collect();
    unsafe {
        ctx.CreateGradientStopCollection(
            &stops,
            D2D1_COLOR_SPACE_SRGB,
            D2D1_COLOR_SPACE_SRGB,
            D2D1_BUFFER_PRECISION_8BPC_UNORM,
            D2D1_EXTEND_MODE_CLAMP,
            D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT,
        )
    }
}

unsafe fn radial(
    ctx: &ID2D1DeviceContext3,
    x: f32,
    y: f32,
    r: f32,
    stops: &[(f32, D2D1_COLOR_F)],
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1RadialGradientBrush> {
    unsafe {
        let stops = gradient(ctx, stops)?;
        ctx.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: v(x, y),
                gradientOriginOffset: v(0.0, 0.0),
                radiusX: r,
                radiusY: r,
            },
            None,
            &stops,
        )
    }
}

/// Closed shape from a start point and two cubic Bézier segments.
unsafe fn two_curve_shape(
    factory: &ID2D1Factory1,
    start: Vector2,
    a: D2D1_BEZIER_SEGMENT,
    b: D2D1_BEZIER_SEGMENT,
) -> Result<ID2D1PathGeometry1> {
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&a);
        sink.AddBezier(&b);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geometry)
    }
}

fn seg(x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) -> D2D1_BEZIER_SEGMENT {
    D2D1_BEZIER_SEGMENT {
        point1: v(x1, y1),
        point2: v(x2, y2),
        point3: v(x3, y3),
    }
}

unsafe fn teardrop(factory: &ID2D1Factory1) -> Result<ID2D1PathGeometry1> {
    unsafe {
        two_curve_shape(
            factory,
            v(32.0, 8.0),
            seg(52.0, 20.0, 48.0, 46.0, 32.0, 58.0),
            seg(16.0, 46.0, 12.0, 20.0, 32.0, 8.0),
        )
    }
}

unsafe fn star_shape(factory: &ID2D1Factory1) -> Result<ID2D1PathGeometry1> {
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        let (outer, inner) = (28.0_f32, 11.5_f32);
        let point = |i: usize| {
            let r = if i % 2 == 0 { outer } else { inner };
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            v(C + r * a.cos(), C + 2.0 + r * a.sin())
        };
        sink.BeginFigure(point(0), D2D1_FIGURE_BEGIN_FILLED);
        for i in 1..10 {
            sink.AddLine(point(i));
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geometry)
    }
}

unsafe fn leaf_shape(factory: &ID2D1Factory1) -> Result<ID2D1PathGeometry1> {
    unsafe {
        two_curve_shape(
            factory,
            v(32.0, 4.0),
            seg(56.0, 16.0, 56.0, 44.0, 32.0, 60.0),
            seg(8.0, 44.0, 8.0, 16.0, 32.0, 4.0),
        )
    }
}

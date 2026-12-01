//! Shared Direct2D-on-DirectComposition drawing for the launcher and the
//! Discord widget, including the liquid-glass look.

use crate::render::{color, create_d3d};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_TEXT_METRICS,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_CREATE_FACTORY_FLAGS, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows_numerics::Vector2;

const CORONA: u32 = 0xFFB547;
const FLARE: u32 = 0xFF7A3D;
const VOID: u32 = 0x07080D;

pub(crate) fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

pub(crate) fn rounded(r: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: r,
        radiusX: radius,
        radiusY: radius,
    }
}

pub(crate) fn inside(r: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub(crate) struct Gfx {
    _d3d: windows::Win32::Graphics::Direct3D11::ID3D11Device,
    pub ctx: ID2D1DeviceContext,
    pub swapchain: IDXGISwapChain1,
    pub target: ID2D1Bitmap1,
    _dcomp_target: IDCompositionTarget,
    pub visual: IDCompositionVisual,
    pub dcomp: IDCompositionDevice,
    pub dwrite: IDWriteFactory,
}

impl Gfx {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        // SAFETY: COM objects owned by the dock thread.
        unsafe {
            let d3d = create_d3d(false)?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let ctx = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width.max(1),
                Height: height.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swapchain = dxgi_factory.CreateSwapChainForComposition(&d3d, &desc, None)?;
            let buffer: IDXGISurface = swapchain.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target = ctx.CreateBitmapFromDxgiSurface(&buffer, Some(&props))?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let dcomp_target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&swapchain)?;
            dcomp_target.SetRoot(&visual)?;
            dcomp.Commit()?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                _d3d: d3d,
                ctx,
                swapchain,
                target,
                _dcomp_target: dcomp_target,
                visual,
                dcomp,
                dwrite,
            })
        }
    }

    pub fn solid(&self, c: D2D1_COLOR_F) -> Result<ID2D1Brush> {
        // SAFETY: brush on our context.
        unsafe { self.ctx.CreateSolidColorBrush(&c, None)?.cast() }
    }

    pub fn linear(
        &self,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, D2D1_COLOR_F)],
    ) -> Result<ID2D1Brush> {
        let stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, color)| D2D1_GRADIENT_STOP { position, color })
            .collect();
        // SAFETY: gradient resources on our context.
        unsafe {
            let rt: ID2D1RenderTarget = self.ctx.cast()?;
            let collection =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: from.0,
                    Y: from.1,
                },
                endPoint: Vector2 { X: to.0, Y: to.1 },
            };
            self.ctx
                .CreateLinearGradientBrush(&props, None, &collection)?
                .cast()
        }
    }

    pub fn radial(
        &self,
        center: (f32, f32),
        radius: (f32, f32),
        stops: &[(f32, D2D1_COLOR_F)],
    ) -> Result<ID2D1Brush> {
        let stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, color)| D2D1_GRADIENT_STOP { position, color })
            .collect();
        // SAFETY: gradient resources on our context.
        unsafe {
            let rt: ID2D1RenderTarget = self.ctx.cast()?;
            let collection =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: Vector2 {
                    X: center.0,
                    Y: center.1,
                },
                gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
                radiusX: radius.0,
                radiusY: radius.1,
            };
            self.ctx
                .CreateRadialGradientBrush(&props, None, &collection)?
                .cast()
        }
    }

    pub fn format(
        &self,
        font: PCWSTR,
        weight: DWRITE_FONT_WEIGHT,
        size: f32,
    ) -> Result<IDWriteTextFormat> {
        // SAFETY: DirectWrite factory call.
        unsafe {
            self.dwrite.CreateTextFormat(
                font,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )
        }
    }

    /// Draws `text` in `r`; returns the text width.
    pub fn text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        r: D2D_RECT_F,
        brush: &ID2D1Brush,
    ) -> f32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: layout and drawing inside BeginDraw on this thread.
        unsafe {
            let Ok(layout) = self.dwrite.CreateTextLayout(
                &wide,
                format,
                (r.right - r.left).max(1.0),
                (r.bottom - r.top).max(1.0),
            ) else {
                return 0.0;
            };
            self.ctx.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            m.widthIncludingTrailingWhitespace
        }
    }

    /// A liquid-glass shape: tinted fill, top sheen and a specular rim that is
    /// bright at the top-left and bottom-right edges.
    pub fn glass(
        &self,
        r: D2D_RECT_F,
        radius: f32,
        s: f32,
        tint: f32,
        rim: f32,
        fade: f32,
    ) -> Result<()> {
        let g = self;
        let shape = rounded(r, radius);
        let fill = g.linear(
            (r.left, r.top),
            (r.left, r.bottom),
            &[
                (0.0, color(0xFFFFFF, 0.10 * tint * fade)),
                (0.45, color(0xFFFFFF, 0.04 * tint * fade)),
                (1.0, color(0xFFFFFF, 0.07 * tint * fade)),
            ],
        )?;
        let rim_brush = g.linear(
            (r.left, r.top),
            (r.right, r.bottom),
            &[
                (0.0, color(0xFFFFFF, 0.70 * rim * fade)),
                (0.22, color(0xFFFFFF, 0.16 * rim * fade)),
                (0.6, color(0xFFFFFF, 0.06 * rim * fade)),
                (1.0, color(0xFFFFFF, 0.42 * rim * fade)),
            ],
        )?;
        let inner = g.solid(color(0xFFFFFF, 0.05 * rim * fade))?;
        let inset = 1.6 * s;
        // SAFETY: drawing inside BeginDraw on this thread.
        unsafe {
            g.ctx.FillRoundedRectangle(&shape, &fill);
            g.ctx.DrawRoundedRectangle(
                &rounded(
                    rect(r.left + 0.6, r.top + 0.6, r.right - 0.6, r.bottom - 0.6),
                    radius,
                ),
                &rim_brush,
                1.2 * s,
                None,
            );
            g.ctx.DrawRoundedRectangle(
                &rounded(
                    rect(
                        r.left + inset,
                        r.top + inset,
                        r.right - inset,
                        r.bottom - inset,
                    ),
                    (radius - inset).max(0.0),
                ),
                &inner,
                1.0,
                None,
            );
        }
        Ok(())
    }

    pub fn logo(&self, cx: f32, cy: f32, size: f32, fade: f32) -> Result<()> {
        let g = self;
        let disc = |dx: f32, dy: f32, rad: f32| D2D1_ELLIPSE {
            point: Vector2 {
                X: cx + dx * size,
                Y: cy + dy * size,
            },
            radiusX: rad * size,
            radiusY: rad * size,
        };
        // SAFETY: drawing inside BeginDraw on this thread.
        unsafe {
            g.ctx
                .FillEllipse(&disc(0.0, 0.0, 0.40), &g.solid(color(CORONA, fade))?);
            g.ctx
                .FillEllipse(&disc(0.0, 0.0, 0.36), &g.solid(color(FLARE, fade))?);
            g.ctx
                .FillEllipse(&disc(0.035, 0.022, 0.355), &g.solid(color(VOID, fade))?);
        }
        Ok(())
    }
}

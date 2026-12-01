//! Direct2D drawing of the dock into a composition swap chain.

use std::collections::HashMap;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1GradientStopCollection, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_METRICS,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows_numerics::Vector2;

pub fn color(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

const NAVY: u32 = 0x0E1220;
const CORONA: u32 = 0xFFB547;
const FLARE: u32 = 0xFF7A3D;
const VOID: u32 = 0x07080D;

/// One icon to draw, in window pixels.
pub struct IconDraw<'a> {
    pub key: &'a str,
    pub rect: D2D_RECT_F,
    pub start: bool,
    /// Time and date for the clock icon.
    pub clock: Option<(String, String)>,
    /// 0 = not running, 1 = running, 2 = in front.
    pub indicator: u8,
    /// Indicator position (center).
    pub dot: (f32, f32),
}

pub struct Frame<'a> {
    pub plate: D2D_RECT_F,
    pub radius: f32,
    pub icons: Vec<IconDraw<'a>>,
    /// Label text and its anchor (center of the label box).
    pub label: Option<(&'a str, (f32, f32))>,
    pub scale: f32,
}

pub struct Renderer {
    _d3d: ID3D11Device,
    ctx: ID2D1DeviceContext,
    swapchain: IDXGISwapChain1,
    target: ID2D1Bitmap1,
    _dcomp_target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    _dcomp: IDCompositionDevice,
    dwrite: IDWriteFactory,
    text: Option<(f32, IDWriteTextFormat)>,
    icons: HashMap<String, Option<ID2D1Bitmap1>>,
}

pub(crate) fn create_d3d(software: bool) -> Result<ID3D11Device> {
    let drivers = if software {
        vec![D3D_DRIVER_TYPE_WARP]
    } else {
        vec![D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP]
    };
    let mut last = None;
    for driver in drivers {
        let mut device = None;
        // SAFETY: device creation with out-parameters.
        let r = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        match (r, device) {
            (Ok(()), Some(d)) => return Ok(d),
            (Err(e), _) => last = Some(e),
            _ => {}
        }
    }
    Err(last.unwrap_or_else(windows::core::Error::empty))
}

impl Renderer {
    pub fn new(hwnd: HWND, width: u32, height: u32, software: bool) -> Result<Self> {
        // SAFETY: COM objects owned by the dock thread.
        unsafe {
            let d3d = create_d3d(software)?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let ctx = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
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
            let target = Self::target_of(&ctx, &swapchain)?;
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
                _visual: visual,
                _dcomp: dcomp,
                dwrite,
                text: None,
                icons: HashMap::new(),
            })
        }
    }

    unsafe fn target_of(
        ctx: &ID2D1DeviceContext,
        swapchain: &IDXGISwapChain1,
    ) -> Result<ID2D1Bitmap1> {
        unsafe {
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
            ctx.CreateBitmapFromDxgiSurface(&buffer, Some(&props))
        }
    }

    /// Forgets cached icons (size or DPI changed).
    pub fn clear_icons(&mut self) {
        self.icons.clear();
    }

    pub fn has_icon(&self, key: &str) -> bool {
        self.icons.contains_key(key)
    }

    pub fn set_icon(&mut self, key: &str, pixels: Option<ec_win::apps::IconPixels>) {
        let bitmap = pixels.and_then(|p| {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                ..Default::default()
            };
            // SAFETY: the pixel buffer outlives the call.
            unsafe {
                self.ctx
                    .CreateBitmap(
                        D2D_SIZE_U {
                            width: p.width,
                            height: p.height,
                        },
                        Some(p.bgra.as_ptr() as *const _),
                        p.width * 4,
                        &props,
                    )
                    .ok()
            }
        });
        self.icons.insert(key.to_string(), bitmap);
    }

    fn brush(&self, c: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: brush on our context.
        unsafe { self.ctx.CreateSolidColorBrush(&c, None) }
    }

    fn text_format(&mut self, scale: f32) -> Result<IDWriteTextFormat> {
        if let Some((s, f)) = &self.text {
            if (*s - scale).abs() < 0.01 {
                return Ok(f.clone());
            }
        }
        // SAFETY: DirectWrite factory call with static strings.
        let format = unsafe {
            self.dwrite.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.0 * scale,
                w!(""),
            )?
        };
        self.text = Some((scale, format.clone()));
        Ok(format)
    }

    pub fn draw(&mut self, frame: &Frame) -> Result<()> {
        let plate_fill = self.brush(color(NAVY, 0.74))?;
        let plate_line = self.brush(color(0xFFFFFF, 0.14))?;
        let dot = self.brush(color(CORONA, 0.95))?;
        let dim = self.brush(color(0xFFFFFF, 0.55))?;
        let ph = self.brush(color(0x3F4560, 1.0))?;
        let format = self.text_format(frame.scale)?;
        // SAFETY: all resources belong to this context and thread.
        unsafe {
            self.ctx.SetTarget(&self.target);
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&D2D1_COLOR_F::default()));

            let plate = D2D1_ROUNDED_RECT {
                rect: frame.plate,
                radiusX: frame.radius,
                radiusY: frame.radius,
            };
            self.draw_glass_plate(&plate, frame.scale, &plate_fill)?;

            for icon in &frame.icons {
                if let Some((time, date)) = &icon.clock {
                    self.draw_clock(icon.rect, time, date)?;
                } else if icon.start {
                    self.draw_logo(icon.rect)?;
                } else if let Some(Some(bitmap)) = self.icons.get(icon.key) {
                    self.ctx.DrawBitmap(
                        bitmap,
                        Some(&icon.rect),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    );
                } else {
                    let r = &icon.rect;
                    let rr = D2D1_ROUNDED_RECT {
                        rect: *r,
                        radiusX: (r.right - r.left) * 0.22,
                        radiusY: (r.right - r.left) * 0.22,
                    };
                    self.ctx.FillRoundedRectangle(&rr, &ph);
                }
                if icon.indicator > 0 {
                    let (x, y) = icon.dot;
                    let r = 2.5 * frame.scale;
                    let wide = if icon.indicator == 2 { r * 2.2 } else { r };
                    let pill = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: x - wide,
                            top: y - r,
                            right: x + wide,
                            bottom: y + r,
                        },
                        radiusX: r,
                        radiusY: r,
                    };
                    let b = if icon.indicator == 2 { &dot } else { &dim };
                    self.ctx.FillRoundedRectangle(&pill, b);
                }
            }

            if let Some((text, (cx, cy))) = frame.label {
                let wide: Vec<u16> = text.encode_utf16().collect();
                if let Ok(layout) =
                    self.dwrite
                        .CreateTextLayout(&wide, &format, 600.0 * frame.scale, 100.0)
                {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    let _ = layout.GetMetrics(&mut m);
                    let (pw, phh) = (10.0 * frame.scale, 5.0 * frame.scale);
                    let bg = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx - m.width / 2.0 - pw,
                            top: cy - m.height / 2.0 - phh,
                            right: cx + m.width / 2.0 + pw,
                            bottom: cy + m.height / 2.0 + phh,
                        },
                        radiusX: 7.0 * frame.scale,
                        radiusY: 7.0 * frame.scale,
                    };
                    self.ctx.FillRoundedRectangle(&bg, &plate_fill);
                    self.ctx.DrawRoundedRectangle(&bg, &plate_line, 1.0, None);
                    let white = self.brush(color(0xF2F3F5, 1.0))?;
                    self.ctx.DrawTextLayout(
                        Vector2 {
                            X: cx - m.width / 2.0,
                            Y: cy - m.height / 2.0,
                        },
                        &layout,
                        &white,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
            }

            let end = self.ctx.EndDraw(None, None);
            self.ctx.SetTarget(None);
            end?;
            self.swapchain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    /// Liquid-glass plate: dark tint, top sheen, a specular rim bright at the
    /// top-left and bottom-right, and a faint inner line.
    fn draw_glass_plate(
        &self,
        plate: &D2D1_ROUNDED_RECT,
        scale: f32,
        tint: &ID2D1SolidColorBrush,
    ) -> Result<()> {
        let r = plate.rect;
        let stops = |list: &[(f32, D2D1_COLOR_F)]| -> Result<ID2D1GradientStopCollection> {
            let v: Vec<D2D1_GRADIENT_STOP> = list
                .iter()
                .map(|&(position, color)| D2D1_GRADIENT_STOP { position, color })
                .collect();
            let rt: ID2D1RenderTarget = self.ctx.cast()?;
            // SAFETY: gradient resource on our context.
            unsafe { rt.CreateGradientStopCollection(&v, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
        };
        let linear = |from: (f32, f32), to: (f32, f32), list: &[(f32, D2D1_COLOR_F)]| {
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: from.0,
                    Y: from.1,
                },
                endPoint: Vector2 { X: to.0, Y: to.1 },
            };
            let collection = stops(list)?;
            // SAFETY: brush on our context.
            unsafe {
                self.ctx
                    .CreateLinearGradientBrush(&props, None, &collection)
            }
        };
        let sheen = linear(
            (r.left, r.top),
            (r.left, r.bottom),
            &[
                (0.0, color(0xFFFFFF, 0.13)),
                (0.5, color(0xFFFFFF, 0.03)),
                (1.0, color(0xFFFFFF, 0.06)),
            ],
        )?;
        let rim = linear(
            (r.left, r.top),
            (r.right, r.bottom),
            &[
                (0.0, color(0xFFFFFF, 0.62)),
                (0.25, color(0xFFFFFF, 0.14)),
                (0.65, color(0xFFFFFF, 0.06)),
                (1.0, color(0xFFFFFF, 0.38)),
            ],
        )?;
        let inner = self.brush(color(0xFFFFFF, 0.05))?;
        let inset = 1.5 * scale;
        let inner_plate = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: r.left + inset,
                top: r.top + inset,
                right: r.right - inset,
                bottom: r.bottom - inset,
            },
            radiusX: (plate.radiusX - inset).max(0.0),
            radiusY: (plate.radiusY - inset).max(0.0),
        };
        // SAFETY: drawing inside BeginDraw/EndDraw on this thread.
        unsafe {
            self.ctx.FillRoundedRectangle(plate, tint);
            self.ctx.FillRoundedRectangle(plate, &sheen);
            self.ctx
                .DrawRoundedRectangle(plate, &rim, 1.2 * scale, None);
            self.ctx
                .DrawRoundedRectangle(&inner_plate, &inner, 1.0, None);
        }
        Ok(())
    }

    /// Time over date, centered in the icon square.
    fn draw_clock(&self, r: D2D_RECT_F, time: &str, date: &str) -> Result<()> {
        let size = r.right - r.left;
        let white = self.brush(color(0xF2F3F5, 1.0))?;
        let accent = self.brush(color(CORONA, 1.0))?;
        let tile = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: size * 0.22,
            radiusY: size * 0.22,
        };
        // SAFETY: drawing inside BeginDraw/EndDraw on this thread.
        unsafe {
            self.ctx
                .FillRoundedRectangle(&tile, &self.brush(color(0x1A2036, 1.0))?);
            for (text, em, top, brush) in [(time, 0.30, 0.18, &white), (date, 0.21, 0.56, &accent)]
            {
                let format = self.dwrite.CreateTextFormat(
                    w!("Segoe UI Variable Display"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size * em,
                    w!(""),
                )?;
                let wide: Vec<u16> = text.encode_utf16().collect();
                let layout = self
                    .dwrite
                    .CreateTextLayout(&wide, &format, size * 2.0, size)?;
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m)?;
                self.ctx.DrawTextLayout(
                    Vector2 {
                        X: r.left + (size - m.width) / 2.0,
                        Y: r.top + size * top,
                    },
                    &layout,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        }
        Ok(())
    }

    /// The Eclipse mark: a corona ring with the dark disc slightly offset.
    fn draw_logo(&self, r: D2D_RECT_F) -> Result<()> {
        let size = r.right - r.left;
        let c = Vector2 {
            X: (r.left + r.right) / 2.0,
            Y: (r.top + r.bottom) / 2.0,
        };
        let disc = |dx: f32, dy: f32, rad: f32| D2D1_ELLIPSE {
            point: Vector2 {
                X: c.X + dx * size,
                Y: c.Y + dy * size,
            },
            radiusX: rad * size,
            radiusY: rad * size,
        };
        // SAFETY: drawing inside BeginDraw/EndDraw on this thread.
        unsafe {
            self.ctx
                .FillEllipse(&disc(0.0, 0.0, 0.40), &self.brush(color(CORONA, 1.0))?);
            self.ctx
                .FillEllipse(&disc(0.0, 0.0, 0.36), &self.brush(color(FLARE, 1.0))?);
            self.ctx
                .FillEllipse(&disc(0.035, 0.022, 0.355), &self.brush(color(VOID, 1.0))?);
        }
        Ok(())
    }
}

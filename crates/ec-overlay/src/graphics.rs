//! GPU resources: one shared device, one composition surface per monitor.

use crate::atlas;
use crate::monitors::MonitorRect;
use ec_core::particles::{Field, Particle, Sprite, PILE_COLUMN};
use std::sync::Once;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{COLORREF, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_RECT_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext3, ID2D1Factory1, ID2D1SpriteBatch,
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_SPRITE_OPTIONS_NONE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetLayeredWindowAttributes,
    SetWindowPos, ShowWindow, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_SHOWNOACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_numerics::Matrix3x2;

const CLASS_NAME: windows::core::PCWSTR = w!("EclipseCustomOverlay");

/// Shared device-level resources.
pub struct Graphics {
    d3d: ID3D11Device,
    dxgi_factory: IDXGIFactory2,
    dcomp: IDCompositionDevice,
    ctx: ID2D1DeviceContext3,
    atlas: ID2D1Bitmap1,
    batch: ID2D1SpriteBatch,
    // Reused per frame to avoid allocations.
    dest: Vec<D2D_RECT_F>,
    src: Vec<D2D_RECT_U>,
    colors: Vec<D2D1_COLOR_F>,
    transforms: Vec<Matrix3x2>,
}

fn create_d3d(software: bool) -> Result<ID3D11Device> {
    let mut last_err = None;
    // Hardware first; WARP (CPU) keeps effects working on broken drivers or RDP.
    // `software` picks WARP directly: ~12 MB instead of ~160 MB, ~4× the CPU
    // (ADR-0031, docs/PERF.md).
    let drivers = if software {
        vec![D3D_DRIVER_TYPE_WARP]
    } else {
        vec![D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP]
    };
    for driver in drivers {
        let mut device = None;
        // SAFETY: standard device creation with out-parameters.
        let result = unsafe {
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
        match (result, device) {
            (Ok(()), Some(device)) => return Ok(device),
            (Err(e), _) => last_err = Some(e),
            (Ok(()), None) => {}
        }
    }
    Err(last_err.unwrap_or_else(windows::core::Error::empty))
}

impl Graphics {
    pub fn new(software: bool) -> Result<Self> {
        // SAFETY: COM object creation on the overlay thread, which owns them.
        unsafe {
            let d3d = create_d3d(software)?;
            let dxgi_device: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device = factory.CreateDevice(&dxgi_device)?;
            let ctx: ID2D1DeviceContext3 = d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
                .cast()?;
            let atlas = atlas::build(&ctx, &factory)?;
            let batch = ctx.CreateSpriteBatch()?;
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            Ok(Self {
                d3d,
                dxgi_factory,
                dcomp,
                ctx,
                atlas,
                batch,
                dest: Vec::new(),
                src: Vec::new(),
                colors: Vec::new(),
                transforms: Vec::new(),
            })
        }
    }

    /// Draws one frame (seasonal field and/or cursor trail) and presents it.
    pub fn render(
        &mut self,
        surface: &Surface,
        field: Option<&Field>,
        trail: &[Particle],
    ) -> Result<()> {
        self.fill_sprites(field, trail);
        // SAFETY: all resources belong to this device and thread.
        unsafe {
            self.ctx.SetTarget(&surface.target);
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&D2D1_COLOR_F::default()));
            // Sprite batches require aliased mode.
            self.ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            let count = self.dest.len() as u32;
            self.batch.Clear();
            if count > 0 {
                self.batch.AddSprites(
                    count,
                    self.dest.as_ptr(),
                    Some(self.src.as_ptr()),
                    Some(self.colors.as_ptr()),
                    Some(self.transforms.as_ptr()),
                    size_of::<D2D_RECT_F>() as u32,
                    size_of::<D2D_RECT_U>() as u32,
                    size_of::<D2D1_COLOR_F>() as u32,
                    size_of::<Matrix3x2>() as u32,
                )?;
                self.ctx.DrawSpriteBatch(
                    &self.batch,
                    0,
                    count,
                    &self.atlas,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    D2D1_SPRITE_OPTIONS_NONE,
                );
            }
            let end = self.ctx.EndDraw(None, None);
            self.ctx.SetTarget(None);
            end?;
            surface.swapchain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    fn fill_sprites(&mut self, field: Option<&Field>, trail: &[Particle]) {
        self.dest.clear();
        self.src.clear();
        self.colors.clear();
        self.transforms.clear();

        let particles = field.map(Field::particles).unwrap_or_default();
        for p in particles.iter().chain(trail) {
            let half = p.size * 0.5;
            self.dest.push(D2D_RECT_F {
                left: -half,
                top: -half,
                right: half,
                bottom: half,
            });
            self.src.push(atlas::source_rect(p.sprite));
            self.colors.push(D2D1_COLOR_F {
                r: p.tint[0],
                g: p.tint[1],
                b: p.tint[2],
                a: p.opacity.clamp(0.0, 1.0),
            });
            // Row-vector convention: rotate around the origin, then move to (x, y).
            let (sin, cos) = p.rotation.sin_cos();
            self.transforms.push(Matrix3x2 {
                M11: cos,
                M12: sin,
                M21: -sin,
                M22: cos,
                M31: p.x,
                M32: p.y,
            });
        }

        let Some(field) = field else { return };
        let floor = field.bounds().floor;
        for (i, &h) in field.pile().heights().iter().enumerate() {
            if h < 0.5 {
                continue;
            }
            let left = i as f32 * PILE_COLUMN;
            // A little overlap hides seams between columns.
            self.dest.push(D2D_RECT_F {
                left: left - 1.0,
                top: floor - h,
                right: left + PILE_COLUMN + 1.0,
                bottom: floor,
            });
            self.src.push(atlas::source_rect(Sprite::Pile));
            self.colors.push(D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            });
            self.transforms.push(Matrix3x2::identity());
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        // Belt and braces: WS_EX_TRANSPARENT already makes clicks pass through.
        return LRESULT(HTTRANSPARENT as isize);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: registering a window class with a static name and wndproc.
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
    });
}

/// A click-through, always-on-top window covering one monitor, with a
/// composition swap chain as its content.
pub struct Surface {
    hwnd: HWND,
    swapchain: IDXGISwapChain1,
    target: ID2D1Bitmap1,
    _dcomp_target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

impl Surface {
    pub fn new(gfx: &Graphics, monitor: &MonitorRect) -> Result<Self> {
        register_class();
        let (w, h) = (monitor.width().max(1), monitor.height().max(1));
        // SAFETY: window and swap chain creation; the window is destroyed in Drop.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!("Eclipse Custom overlay"),
                WS_POPUP,
                monitor.monitor.left,
                monitor.monitor.top,
                w,
                h,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let surface = Self::attach(gfx, hwnd, w as u32, h as u32);
            if surface.is_err() {
                let _ = DestroyWindow(hwnd);
            }
            let surface = surface?;
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(surface)
        }
    }

    unsafe fn attach(gfx: &Graphics, hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let swapchain = gfx
                .dxgi_factory
                .CreateSwapChainForComposition(&gfx.d3d, &desc, None)?;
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
            let target = gfx.ctx.CreateBitmapFromDxgiSurface(&buffer, Some(&props))?;

            let dcomp_target = gfx.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = gfx.dcomp.CreateVisual()?;
            visual.SetContent(&swapchain)?;
            dcomp_target.SetRoot(&visual)?;
            gfx.dcomp.Commit()?;

            Ok(Self {
                hwnd,
                swapchain,
                target,
                _dcomp_target: dcomp_target,
                _visual: visual,
            })
        }
    }

    /// Re-asserts the topmost position; other topmost windows may cover us.
    pub fn raise(&self) {
        // SAFETY: z-order change of our own window.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

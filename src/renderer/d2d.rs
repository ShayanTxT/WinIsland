//! Hardware Direct3D 11 + DirectComposition + Direct2D 1.1 + DirectWrite + WIC GPU engine.

use crate::math::{Color, extract_accent_from_bgra};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{GENERIC_WRITE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1GaussianBlur, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_CAP_STYLE_ROUND, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
    D2D1_COLOR_SPACE_SRGB, D2D1_DEBUG_LEVEL_NONE, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_OPTIONS, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_ROUND, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_UINT32, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Effect, ID2D1Factory1,
    ID2D1Geometry, ID2D1Layer, ID2D1LinearGradientBrush, ID2D1PathGeometry,
    ID2D1RadialGradientBrush, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
    IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory2, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::core::{BOOL, Interface, PCWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontKind {
    Ui,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignX {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignY {
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TextFormatKey {
    kind: FontKind,
    bold: u8,
    size_tenths: u16,
    align_x: AlignX,
    align_y: AlignY,
    rtl: bool,
    wrap: bool,
}

pub struct GpuEngine {
    pub d3d: ID3D11Device,
    pub d3d_ctx: ID3D11DeviceContext,
    pub d2d_factory: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory,

    dcomp: Option<IDCompositionDevice>,
    dcomp_target: Option<IDCompositionTarget>,
    dcomp_visual: Option<IDCompositionVisual>,
    swapchain: Option<IDXGISwapChain1>,
    swap_bmp: Option<ID2D1Bitmap1>,

    offscreen_tex: Option<ID3D11Texture2D>,
    offscreen_bmp: Option<ID2D1Bitmap1>,

    pub solid: ID2D1SolidColorBrush,
    pub round_stroke: ID2D1StrokeStyle,
    formats: HashMap<TextFormatKey, IDWriteTextFormat>,

    pub dpi_scale: f32,
    pub width_dip: f32,
    pub height_dip: f32,
    pub px_w: u32,
    pub px_h: u32,

    pub art_rev: u64,
    pub art_bmp: Option<ID2D1Bitmap1>,
    pub art_blurred_bmp: Option<ID2D1Bitmap1>,
    pub shelf_icons: HashMap<PathBuf, ID2D1Bitmap1>,
}

fn create_d3d() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut dev = None;
    let mut ctx = None;
    unsafe {
        if D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .is_ok()
            && let (Some(d), Some(c)) = (dev, ctx)
        {
            return Ok((d, c));
        }

        let mut dev_w = None;
        let mut ctx_w = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev_w),
            None,
            Some(&mut ctx_w),
        )?;
        Ok((dev_w.unwrap(), ctx_w.unwrap()))
    }
}

impl GpuEngine {
    pub fn new(hwnd: Option<HWND>, width_dip: f32, height_dip: f32) -> windows::core::Result<Self> {
        let (d3d, d3d_ctx) = create_d3d()?;
        let dxgi_dev: IDXGIDevice = d3d.cast()?;
        let d2d_factory: ID2D1Factory1 = unsafe {
            D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                Some(&D2D1_FACTORY_OPTIONS {
                    debugLevel: D2D1_DEBUG_LEVEL_NONE,
                }),
            )?
        };
        let d2d_dev = unsafe { d2d_factory.CreateDevice(&dxgi_dev)? };
        let dc = unsafe { d2d_dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER)? };

        let solid = unsafe { dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)? };
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        let round_stroke: ID2D1StrokeStyle =
            unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None)?.into() };

        let dpi_scale = if let Some(h) = hwnd {
            let d = unsafe { GetDpiForWindow(h) };
            if d > 0 { d as f32 / 96.0 } else { 1.0 }
        } else {
            1.0
        };

        let mut engine = Self {
            d3d,
            d3d_ctx,
            d2d_factory,
            dc,
            dwrite,
            wic,
            dcomp: None,
            dcomp_target: None,
            dcomp_visual: None,
            swapchain: None,
            swap_bmp: None,
            offscreen_tex: None,
            offscreen_bmp: None,
            solid,
            round_stroke,
            formats: HashMap::new(),
            dpi_scale,
            width_dip,
            height_dip,
            px_w: (width_dip * dpi_scale).round().max(1.0) as u32,
            px_h: (height_dip * dpi_scale).round().max(1.0) as u32,
            art_rev: 0,
            art_bmp: None,
            art_blurred_bmp: None,
            shelf_icons: HashMap::new(),
        };

        if let Some(h) = hwnd {
            engine.attach_hwnd(h)?;
        } else {
            engine.ensure_offscreen_target()?;
        }

        Ok(engine)
    }

    pub fn attach_hwnd(&mut self, hwnd: HWND) -> windows::core::Result<()> {
        let d = unsafe { GetDpiForWindow(hwnd) };
        if d > 0 {
            self.dpi_scale = d as f32 / 96.0;
        }
        self.px_w = (self.width_dip * self.dpi_scale).round().max(1.0) as u32;
        self.px_h = (self.height_dip * self.dpi_scale).round().max(1.0) as u32;

        unsafe {
            let dxgi_dev: IDXGIDevice = self.d3d.cast()?;
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: self.px_w,
                Height: self.px_h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: BOOL(0),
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
            let sc = dxgi_factory.CreateSwapChainForComposition(&self.d3d, &sc_desc, None)?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_dev)?;
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&sc)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;

            self.dcomp = Some(dcomp);
            self.dcomp_target = Some(target);
            self.dcomp_visual = Some(visual);
            self.swapchain = Some(sc);
            self.bind_swapchain_bitmap()?;
        }
        Ok(())
    }

    pub fn resize_for_dpi(&mut self, hwnd: HWND) -> windows::core::Result<()> {
        let d = unsafe { GetDpiForWindow(hwnd) };
        let new_scale = if d > 0 { d as f32 / 96.0 } else { 1.0 };
        let nw = (self.width_dip * new_scale).round().max(1.0) as u32;
        let nh = (self.height_dip * new_scale).round().max(1.0) as u32;
        if (new_scale - self.dpi_scale).abs() < 0.005 && nw == self.px_w && nh == self.px_h {
            return Ok(());
        }
        self.dpi_scale = new_scale;
        self.px_w = nw;
        self.px_h = nh;
        unsafe {
            self.dc.SetTarget(None);
            self.swap_bmp = None;
            if let Some(ref sc) = self.swapchain {
                sc.ResizeBuffers(
                    0,
                    self.px_w,
                    self.px_h,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
                self.bind_swapchain_bitmap()?;
            }
            if let Some(ref dcomp) = self.dcomp {
                let _ = dcomp.Commit();
            }
        }
        Ok(())
    }

    unsafe fn bind_swapchain_bitmap(&mut self) -> windows::core::Result<()> {
        let Some(ref sc) = self.swapchain else {
            return Ok(());
        };
        unsafe {
            let surf: IDXGISurface = sc.GetBuffer(0)?;
            let bp = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * self.dpi_scale,
                dpiY: 96.0 * self.dpi_scale,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = self.dc.CreateBitmapFromDxgiSurface(&surf, Some(&bp))?;
            self.dc.SetDpi(96.0 * self.dpi_scale, 96.0 * self.dpi_scale);
            self.dc.SetTarget(&bmp);
            self.swap_bmp = Some(bmp);
        }
        Ok(())
    }

    pub fn ensure_offscreen_target(&mut self) -> windows::core::Result<()> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.px_w,
                Height: self.px_h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex = None;
            self.d3d.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex = tex.unwrap();
            let surf: IDXGISurface = tex.cast()?;
            let bp = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * self.dpi_scale,
                dpiY: 96.0 * self.dpi_scale,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = self.dc.CreateBitmapFromDxgiSurface(&surf, Some(&bp))?;
            self.dc.SetDpi(96.0 * self.dpi_scale, 96.0 * self.dpi_scale);
            self.dc.SetTarget(&bmp);
            self.offscreen_tex = Some(tex);
            self.offscreen_bmp = Some(bmp);
        }
        Ok(())
    }

    pub fn begin_draw(&self) {
        unsafe {
            if let Some(ref bmp) = self.swap_bmp {
                self.dc.SetTarget(bmp);
            } else if let Some(ref bmp) = self.offscreen_bmp {
                self.dc.SetTarget(bmp);
            }
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
        }
    }

    pub fn end_draw(&self) {
        unsafe {
            let _ = self.dc.EndDraw(None, None);
            if let Some(ref sc) = self.swapchain {
                let _ = sc.Present(0, DXGI_PRESENT(0));
            }
        }
    }

    pub fn save_offscreen_png(&self, out_path: &Path) -> windows::core::Result<()> {
        let Some(ref src_tex) = self.offscreen_tex else {
            return Ok(());
        };
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.px_w,
                Height: self.px_h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging = None;
            self.d3d.CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging = staging.unwrap();
            self.d3d_ctx.CopyResource(&staging, src_tex);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.d3d_ctx
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;

            let mut bgra = vec![0u8; (self.px_w * self.px_h * 4) as usize];
            let dst_stride = (self.px_w * 4) as usize;
            let src_ptr = mapped.pData as *const u8;
            for y in 0..self.px_h as usize {
                let row = std::slice::from_raw_parts(
                    src_ptr.add(y * mapped.RowPitch as usize),
                    dst_stride,
                );
                bgra[y * dst_stride..(y + 1) * dst_stride].copy_from_slice(row);
            }
            self.d3d_ctx.Unmap(&staging, 0);

            let wide: Vec<u16> = out_path
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let stream = self.wic.CreateStream()?;
            stream.InitializeFromFilename(PCWSTR(wide.as_ptr()), GENERIC_WRITE.0)?;
            let encoder = self.wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.unwrap();
            frame.Initialize(None)?;
            frame.SetSize(self.px_w, self.px_h)?;
            let mut fmt = GUID_WICPixelFormat32bppPBGRA;
            frame.SetPixelFormat(&mut fmt)?;
            frame.WritePixels(self.px_h, dst_stride as u32, &bgra)?;
            frame.Commit()?;
            encoder.Commit()?;
        }
        Ok(())
    }

    pub fn update_album_art(
        &mut self,
        rev: u64,
        bytes: Option<&[u8]>,
        fallback_app: &str,
    ) -> Color {
        if rev == self.art_rev && self.art_bmp.is_some() {
            return crate::math::app_accent_fallback(fallback_app);
        }
        self.art_rev = rev;
        self.art_bmp = None;
        self.art_blurred_bmp = None;

        let Some(raw) = bytes else {
            return crate::math::app_accent_fallback(fallback_app);
        };
        if raw.is_empty() {
            return crate::math::app_accent_fallback(fallback_app);
        }

        let Some((w, h, pixels)) = self.decode_image_pbgra(raw) else {
            return crate::math::app_accent_fallback(fallback_app);
        };
        let accent = extract_accent_from_bgra(&pixels, w, h, fallback_app);
        if let Some(bmp) = self.create_pbgra_bitmap(w, h, &pixels) {
            self.art_blurred_bmp = self.make_blurred_bitmap(&bmp, w, h, 20.0);
            self.art_bmp = Some(bmp);
        }
        accent
    }

    pub fn decode_image_pbgra(&self, raw: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            let stream = self.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(raw).ok()?;
            let decoder = self
                .wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let mut w = 0u32;
            let mut h = 0u32;
            frame.GetSize(&mut w, &mut h).ok()?;
            if w == 0 || h == 0 {
                return None;
            }
            let conv = self.wic.CreateFormatConverter().ok()?;
            conv.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
            let stride = w * 4;
            let mut pixels = vec![0u8; (stride * h) as usize];
            conv.CopyPixels(std::ptr::null(), stride, &mut pixels).ok()?;
            Some((w, h, pixels))
        }
    }

    pub fn create_pbgra_bitmap(&self, w: u32, h: u32, pixels: &[u8]) -> Option<ID2D1Bitmap1> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: Default::default(),
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            self.dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    Some(pixels.as_ptr() as *const core::ffi::c_void),
                    w * 4,
                    &props,
                )
                .ok()
        }
    }

    fn make_blurred_bitmap(
        &self,
        src: &ID2D1Bitmap1,
        w: u32,
        h: u32,
        sigma: f32,
    ) -> Option<ID2D1Bitmap1> {
        unsafe {
            let target_w = w.clamp(32, 256);
            let target_h = h.clamp(32, 256);
            let bp = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let prev_target = self.dc.GetTarget().ok();
            let dst = self
                .dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: target_w,
                        height: target_h,
                    },
                    None,
                    0,
                    &bp,
                )
                .ok()?;

            let blur: ID2D1Effect = self.dc.CreateEffect(&CLSID_D2D1GaussianBlur).ok()?;
            blur.SetInput(0, src, true);
            let _ = blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &sigma.to_le_bytes(),
            );
            let border_hard = 1u32;
            let _ = blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32,
                D2D1_PROPERTY_TYPE_UINT32,
                &border_hard.to_le_bytes(),
            );

            self.dc.SetTarget(&dst);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
            if let Ok(out_img) = blur.GetOutput() {
                let mut cur_xf = Matrix3x2::default();
                self.dc.GetTransform(&mut cur_xf);
                let scale_xf = Matrix3x2 {
                    m11: target_w as f32 / w.max(1) as f32,
                    m12: 0.0,
                    m21: 0.0,
                    m22: target_h as f32 / h.max(1) as f32,
                    m31: 0.0,
                    m32: 0.0,
                };
                self.dc.SetTransform(&scale_xf);
                self.dc.DrawImage(
                    &out_img,
                    None,
                    None,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    Default::default(),
                );
                self.dc.SetTransform(&cur_xf);
            }
            let _ = self.dc.EndDraw(None, None);
            self.dc.SetTarget(prev_target.as_ref());
            Some(dst)
        }
    }

    pub fn ensure_shelf_icon(&mut self, path: &Path) -> Option<ID2D1Bitmap1> {
        if let Some(b) = self.shelf_icons.get(path) {
            return Some(b.clone());
        }
        let (w, h, px) = crate::services::shelf::extract_shell_icon_bgra(path, 64)?;
        let bmp = self.create_pbgra_bitmap(w, h, &px)?;
        if self.shelf_icons.len() > 64 {
            self.shelf_icons.clear();
        }
        self.shelf_icons.insert(path.to_path_buf(), bmp.clone());
        Some(bmp)
    }

    pub fn set_brush(&self, c: Color) {
        unsafe {
            self.solid.SetColor(&D2D1_COLOR_F {
                r: c.r,
                g: c.g,
                b: c.b,
                a: c.a,
            });
        }
    }

    pub fn fill_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        if w <= 0.1 || h <= 0.1 || c.a <= 0.002 {
            return;
        }
        self.set_brush(c);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.dc.FillRoundedRectangle(&rr, &self.solid);
        }
    }

    pub fn draw_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, stroke_w: f32, c: Color) {
        if w <= 0.1 || h <= 0.1 || c.a <= 0.002 {
            return;
        }
        self.set_brush(c);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.dc.DrawRoundedRectangle(&rr, &self.solid, stroke_w, None);
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, c: Color) {
        if r <= 0.1 || c.a <= 0.002 {
            return;
        }
        self.set_brush(c);
        let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: Vector2 { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.dc.FillEllipse(&ell, &self.solid);
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, c: Color) {
        if c.a <= 0.002 {
            return;
        }
        self.set_brush(c);
        unsafe {
            self.dc.DrawLine(
                Vector2 { x: x1, y: y1 },
                Vector2 { x: x2, y: y2 },
                &self.solid,
                w,
                Some(&self.round_stroke),
            );
        }
    }

    pub fn fill_radial_glow(
        &self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        inner: Color,
        mid: Color,
        outer: Color,
    ) {
        if rx <= 1.0 || ry <= 1.0 {
            return;
        }
        unsafe {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F {
                        r: inner.r,
                        g: inner.g,
                        b: inner.b,
                        a: inner.a,
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 0.55,
                    color: D2D1_COLOR_F {
                        r: mid.r,
                        g: mid.g,
                        b: mid.b,
                        a: mid.a,
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F {
                        r: outer.r,
                        g: outer.g,
                        b: outer.b,
                        a: outer.a,
                    },
                },
            ];
            let Ok(gsc) = self.dc.CreateGradientStopCollection(
                &stops,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            ) else {
                return;
            };
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: Vector2 { x: cx, y: cy },
                gradientOriginOffset: Vector2 { x: 0.0, y: 0.0 },
                radiusX: rx,
                radiusY: ry,
            };
            if let Ok(brush) = self.dc.CreateRadialGradientBrush(&props, None, &gsc) {
                let brush: ID2D1RadialGradientBrush = brush;
                let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { x: cx, y: cy },
                    radiusX: rx,
                    radiusY: ry,
                };
                self.dc.FillEllipse(&ell, &brush);
            }
        }
    }

    pub fn fill_linear_round_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        c0: Color,
        c1: Color,
        vertical: bool,
    ) {
        if w <= 0.5 || h <= 0.5 {
            return;
        }
        unsafe {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F {
                        r: c0.r,
                        g: c0.g,
                        b: c0.b,
                        a: c0.a,
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F {
                        r: c1.r,
                        g: c1.g,
                        b: c1.b,
                        a: c1.a,
                    },
                },
            ];
            let Ok(gsc) = self.dc.CreateGradientStopCollection(
                &stops,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            ) else {
                return;
            };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 { x, y },
                endPoint: if vertical {
                    Vector2 { x, y: y + h }
                } else {
                    Vector2 { x: x + w, y }
                },
            };
            if let Ok(brush) = self.dc.CreateLinearGradientBrush(&props, None, &gsc) {
                let brush: ID2D1LinearGradientBrush = brush;
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + h,
                    },
                    radiusX: r,
                    radiusY: r,
                };
                self.dc.FillRoundedRectangle(&rr, &brush);
            }
        }
    }

    pub fn draw_arc(
        &self,
        cx: f32,
        cy: f32,
        radius: f32,
        start_deg: f32,
        sweep_deg: f32,
        width: f32,
        c: Color,
    ) {
        if sweep_deg.abs() < 0.5 || radius <= 0.5 || c.a <= 0.002 {
            return;
        }
        let clamped_sweep = sweep_deg.clamp(-359.8, 359.8);
        let a0 = start_deg.to_radians();
        let a1 = (start_deg + clamped_sweep).to_radians();
        let p0 = Vector2 {
            x: cx + radius * a0.cos(),
            y: cy + radius * a0.sin(),
        };
        let p1 = Vector2 {
            x: cx + radius * a1.cos(),
            y: cy + radius * a1.sin(),
        };
        unsafe {
            let Ok(path) = self.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let path: ID2D1PathGeometry = path.into();
            let Ok(sink) = path.Open() else {
                return;
            };
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: p1,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if clamped_sweep.abs() > 180.0 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                self.set_brush(c);
                self.dc
                    .DrawGeometry(&path, &self.solid, width, Some(&self.round_stroke));
            }
        }
    }

    pub fn draw_bitmap_round(
        &self,
        bmp: &ID2D1Bitmap1,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        alpha: f32,
    ) {
        if w <= 1.0 || h <= 1.0 || alpha <= 0.004 {
            return;
        }
        unsafe {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: r,
                radiusY: r,
            };
            let Ok(geom) = self.d2d_factory.CreateRoundedRectangleGeometry(&rr) else {
                return;
            };
            let g_mask: ID2D1Geometry = geom.into();
            let Ok(layer) = self.dc.CreateLayer(None) else {
                return;
            };
            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rr.rect,
                geometricMask: std::mem::ManuallyDrop::new(Some(g_mask)),
                maskAntialiasMode: Default::default(),
                maskTransform: Matrix3x2::identity(),
                opacity: alpha.clamp(0.0, 1.0),
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: Default::default(),
            };
            self.dc.PushLayer(&params, &layer);
            let sz = bmp.GetSize();
            let src_w = sz.width.max(1.0);
            let src_h = sz.height.max(1.0);
            let scale = (w / src_w).max(h / src_h);
            let draw_w = src_w * scale;
            let draw_h = src_h * scale;
            let dx = x + (w - draw_w) * 0.5;
            let dy = y + (h - draw_h) * 0.5;
            let dst = D2D_RECT_F {
                left: dx,
                top: dy,
                right: dx + draw_w,
                bottom: dy + draw_h,
            };
            self.dc
                .DrawBitmap(bmp, Some(&dst), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            self.dc.PopLayer();
            let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
        }
    }

    pub fn push_clip_geometry(&self, geom: &ID2D1Geometry, bounds: D2D_RECT_F) -> Option<ID2D1Layer> {
        unsafe {
            let layer = self.dc.CreateLayer(None).ok()?;
            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: bounds,
                geometricMask: std::mem::ManuallyDrop::new(Some(geom.clone())),
                maskAntialiasMode: Default::default(),
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: Default::default(),
            };
            self.dc.PushLayer(&params, &layer);
            let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
            Some(layer)
        }
    }

    pub fn draw_bitmap_fill_rect(
        &self,
        bmp: &ID2D1Bitmap1,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
    ) {
        if w <= 1.0 || h <= 1.0 || alpha <= 0.004 {
            return;
        }
        unsafe {
            let sz = bmp.GetSize();
            let src_w = sz.width.max(1.0);
            let src_h = sz.height.max(1.0);
            let scale = (w / src_w).max(h / src_h);
            let draw_w = src_w * scale;
            let draw_h = src_h * scale;
            let dx = x + (w - draw_w) * 0.5;
            let dy = y + (h - draw_h) * 0.5;
            let dst = D2D_RECT_F {
                left: dx,
                top: dy,
                right: dx + draw_w,
                bottom: dy + draw_h,
            };
            self.dc.DrawBitmap(
                bmp,
                Some(&dst),
                alpha.clamp(0.0, 1.0),
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }

    pub fn push_clip_round(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<ID2D1Layer> {
        unsafe {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: r,
                radiusY: r,
            };
            let geom = self.d2d_factory.CreateRoundedRectangleGeometry(&rr).ok()?;
            let g_mask: ID2D1Geometry = geom.into();
            let layer = self.dc.CreateLayer(None).ok()?;
            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rr.rect,
                geometricMask: std::mem::ManuallyDrop::new(Some(g_mask)),
                maskAntialiasMode: Default::default(),
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: Default::default(),
            };
            self.dc.PushLayer(&params, &layer);
            let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
            Some(layer)
        }
    }

    pub fn pop_clip_round(&self, _layer: ID2D1Layer) {
        unsafe {
            self.dc.PopLayer();
        }
    }

    pub fn push_clip_rect(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            self.dc.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                Default::default(),
            );
        }
    }

    pub fn pop_clip_rect(&self) {
        unsafe {
            self.dc.PopAxisAlignedClip();
        }
    }

    pub fn build_notch_geometry(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        bottom_r: f32,
        ear_r: f32,
    ) -> Option<ID2D1PathGeometry> {
        let r = bottom_r.min(w * 0.45).min(h * 0.85).max(2.0);
        let ear = ear_r.min(w * 0.15).min(h * 0.45).max(0.0);
        unsafe {
            let path: ID2D1PathGeometry = self.d2d_factory.CreatePathGeometry().ok()?.into();
            let sink = path.Open().ok()?;
            sink.BeginFigure(Vector2 { x: x - ear, y }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 { x: x - ear * 0.25, y },
                point2: Vector2 { x, y: y + ear * 0.25 },
                point3: Vector2 { x, y: y + ear },
            });
            sink.AddLine(Vector2 { x, y: y + h - r });
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 {
                    x,
                    y: y + h - r * 0.42,
                },
                point2: Vector2 {
                    x: x + r * 0.42,
                    y: y + h,
                },
                point3: Vector2 { x: x + r, y: y + h },
            });
            sink.AddLine(Vector2 {
                x: x + w - r,
                y: y + h,
            });
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 {
                    x: x + w - r * 0.42,
                    y: y + h,
                },
                point2: Vector2 {
                    x: x + w,
                    y: y + h - r * 0.42,
                },
                point3: Vector2 {
                    x: x + w,
                    y: y + h - r,
                },
            });
            sink.AddLine(Vector2 { x: x + w, y: y + ear });
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 {
                    x: x + w,
                    y: y + ear * 0.25,
                },
                point2: Vector2 {
                    x: x + w + ear * 0.25,
                    y,
                },
                point3: Vector2 { x: x + w + ear, y },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().ok()?;
            Some(path)
        }
    }

    pub fn draw_metaball_neck(
        &self,
        pill_x: f32,
        pill_w: f32,
        split_x: f32,
        y: f32,
        h: f32,
        pinch: f32,
        fill: Color,
    ) {
        let x_left = pill_x + pill_w - h * 0.35;
        let x_right = split_x + h * 0.35;
        let cx = (pill_x + pill_w + split_x) * 0.5;
        let cy = y + h * 0.5;
        let neck_half = (h * 0.5 * (1.0 - pinch * 0.92)).max(1.0);
        let y_top = y + 0.5;
        let y_bot = y + h - 0.5;
        unsafe {
            let Ok(p) = self.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let path: ID2D1PathGeometry = p.into();
            let Ok(sink) = path.Open() else {
                return;
            };
            sink.BeginFigure(Vector2 { x: x_left, y: y_top }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 { x: cx - 2.0, y: y_top },
                point2: Vector2 {
                    x: cx - 1.5,
                    y: cy - neck_half,
                },
                point3: Vector2 {
                    x: cx,
                    y: cy - neck_half,
                },
            });
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 {
                    x: cx + 1.5,
                    y: cy - neck_half,
                },
                point2: Vector2 { x: cx + 2.0, y: y_top },
                point3: Vector2 { x: x_right, y: y_top },
            });
            sink.AddLine(Vector2 { x: x_right, y: y_bot });
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 { x: cx + 2.0, y: y_bot },
                point2: Vector2 {
                    x: cx + 1.5,
                    y: cy + neck_half,
                },
                point3: Vector2 {
                    x: cx,
                    y: cy + neck_half,
                },
            });
            sink.AddBezier(&windows::Win32::Graphics::Direct2D::Common::D2D1_BEZIER_SEGMENT {
                point1: Vector2 {
                    x: cx - 1.5,
                    y: cy + neck_half,
                },
                point2: Vector2 { x: cx - 2.0, y: y_bot },
                point3: Vector2 { x: x_left, y: y_bot },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                self.set_brush(fill);
                self.dc.FillGeometry(&path, &self.solid, None);
            }
        }
    }

    fn get_text_format(&mut self, key: TextFormatKey) -> Option<IDWriteTextFormat> {
        if let Some(f) = self.formats.get(&key) {
            return Some(f.clone());
        }
        let family = match key.kind {
            FontKind::Ui => w!("Segoe UI Variable Text"),
            FontKind::Mono => w!("Cascadia Mono"),
        };
        let weight = match key.bold {
            2 => DWRITE_FONT_WEIGHT_BOLD,
            1 => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            _ => DWRITE_FONT_WEIGHT_NORMAL,
        };
        let size = (key.size_tenths as f32) / 10.0;
        unsafe {
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )
                .ok()?;
            let align = match (key.align_x, key.rtl) {
                (AlignX::Center, _) => DWRITE_TEXT_ALIGNMENT_CENTER,
                (AlignX::Left, false) | (AlignX::Right, true) => DWRITE_TEXT_ALIGNMENT_LEADING,
                (AlignX::Right, false) | (AlignX::Left, true) => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(align);
            let _ = fmt.SetParagraphAlignment(match key.align_y {
                AlignY::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            });
            let _ = fmt.SetReadingDirection(if key.rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            });
            let _ = fmt.SetWordWrapping(if key.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if !key.wrap
                && let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt)
            {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = fmt.SetTrimming(&trim, Some(&ellipsis));
            }
            self.formats.insert(key, fmt.clone());
            Some(fmt)
        }
    }

    pub fn measure_text(
        &mut self,
        text: &str,
        kind: FontKind,
        bold: u8,
        size: f32,
        rtl: bool,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let key = TextFormatKey {
            kind,
            bold,
            size_tenths: (size * 10.0).round() as u16,
            align_x: AlignX::Left,
            align_y: AlignY::Center,
            rtl,
            wrap: false,
        };
        let Some(fmt) = self.get_text_format(key) else {
            return 0.0;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let Ok(layout): windows::core::Result<IDWriteTextLayout> =
                self.dwrite.CreateTextLayout(&wide, &fmt, 4096.0, 256.0)
            else {
                return 0.0;
            };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                m.widthIncludingTrailingWhitespace
            } else {
                0.0
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        kind: FontKind,
        bold: u8,
        size: f32,
        align_x: AlignX,
        rtl: bool,
        color: Color,
    ) {
        if text.is_empty() || w <= 1.0 || h <= 1.0 || color.a <= 0.002 {
            return;
        }
        let key = TextFormatKey {
            kind,
            bold,
            size_tenths: (size * 10.0).round() as u16,
            align_x,
            align_y: AlignY::Center,
            rtl,
            wrap: false,
        };
        let Some(fmt) = self.get_text_format(key) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        self.set_brush(color);
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        unsafe {
            self.dc.DrawText(
                &wide,
                &fmt,
                &rect,
                &self.solid,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

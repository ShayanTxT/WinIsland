//! Pure software Direct2D 1.1 + DirectWrite + WIC rendering engine with dynamic DIB
//! and UpdateLayeredWindow per-pixel alpha compositing (zero D3D11/DXGI/GPU driver overhead).

use crate::math::{Color, extract_accent_from_bgra};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{COLORREF, GENERIC_WRITE, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DEBUG_LEVEL_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_OPTIONS, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_GAMMA_2_2, D2D1_LAYER_PARAMETERS, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory1, ID2D1Geometry,
    ID2D1Layer, ID2D1LinearGradientBrush, ID2D1PathGeometry, ID2D1RadialGradientBrush,
    ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory2, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{PCWSTR, w};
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

struct DibSurface {
    hdc: HDC,
    hbmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl DibSurface {
    fn new() -> Self {
        Self {
            hdc: HDC::default(),
            hbmp: HBITMAP::default(),
            old: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            w: 0,
            h: 0,
        }
    }

    fn release(&mut self) {
        unsafe {
            if !self.hdc.is_invalid() && !self.old.is_invalid() {
                SelectObject(self.hdc, self.old);
            }
            if !self.hbmp.is_invalid() {
                let _ = DeleteObject(self.hbmp.into());
            }
            if !self.hdc.is_invalid() {
                let _ = DeleteDC(self.hdc);
            }
        }
        self.hdc = HDC::default();
        self.hbmp = HBITMAP::default();
        self.old = HGDIOBJ::default();
        self.bits = std::ptr::null_mut();
        self.w = 0;
        self.h = 0;
    }

    fn ensure(&mut self, w: i32, h: i32) -> bool {
        let w = w.max(1);
        let h = h.max(1);
        if self.w == w && self.h == h && !self.hbmp.is_invalid() && !self.bits.is_null() {
            return true;
        }
        self.release();
        unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return false;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(hdc);
                return false;
            };
            if hbmp.is_invalid() || bits.is_null() {
                if !hbmp.is_invalid() {
                    let _ = DeleteObject(hbmp.into());
                }
                let _ = DeleteDC(hdc);
                return false;
            }
            let old = SelectObject(hdc, hbmp.into());
            self.hdc = hdc;
            self.hbmp = hbmp;
            self.old = old;
            self.bits = bits as *mut u8;
            self.w = w;
            self.h = h;
            true
        }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        self.release();
    }
}

pub struct GpuEngine {
    pub d2d_factory: ID2D1Factory1,
    pub dc: ID2D1DCRenderTarget,
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory,
    dib: DibSurface,

    pub solid: ID2D1SolidColorBrush,
    pub round_stroke: ID2D1StrokeStyle,
    formats: HashMap<TextFormatKey, IDWriteTextFormat>,
    text_buf: Vec<u16>,

    pub dpi_scale: f32,
    pub width_dip: f32,
    pub height_dip: f32,
    pub px_w: u32,
    pub px_h: u32,

    pub art_rev: u64,
    pub art_bmp: Option<ID2D1Bitmap>,
    pub art_blurred_bmp: Option<ID2D1Bitmap>,
    pub shelf_icons: HashMap<PathBuf, ID2D1Bitmap>,
}

impl GpuEngine {
    pub fn new(hwnd: Option<HWND>, width_dip: f32, height_dip: f32) -> windows::core::Result<Self> {
        let d2d_factory: ID2D1Factory1 = unsafe {
            D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                Some(&D2D1_FACTORY_OPTIONS {
                    debugLevel: D2D1_DEBUG_LEVEL_NONE,
                }),
            )?
        };

        let dpi_scale = if let Some(h) = hwnd {
            let d = unsafe { GetDpiForWindow(h) };
            if d > 0 { d as f32 / 96.0 } else { 1.0 }
        } else {
            1.0
        };

        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0 * dpi_scale,
            dpiY: 96.0 * dpi_scale,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let dc = unsafe { d2d_factory.CreateDCRenderTarget(&rt_props)? };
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

        let mut engine = Self {
            d2d_factory,
            dc,
            dwrite,
            wic,
            dib: DibSurface::new(),
            solid,
            round_stroke,
            formats: HashMap::with_capacity(24),
            text_buf: Vec::with_capacity(128),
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

        let init_w = engine.px_w as i32;
        let init_h = engine.px_h as i32;
        engine.dib.ensure(init_w, init_h);
        Ok(engine)
    }

    pub fn resize_for_dpi(&mut self, hwnd: HWND) -> windows::core::Result<()> {
        let d = unsafe { GetDpiForWindow(hwnd) };
        let new_scale = if d > 0 { d as f32 / 96.0 } else { 1.0 };
        if (new_scale - self.dpi_scale).abs() < 0.005 {
            return Ok(());
        }
        self.dpi_scale = new_scale;
        self.px_w = (self.width_dip * new_scale).round().max(1.0) as u32;
        self.px_h = (self.height_dip * new_scale).round().max(1.0) as u32;
        unsafe {
            self.dc.SetDpi(96.0 * self.dpi_scale, 96.0 * self.dpi_scale);
        }
        Ok(())
    }

    pub fn begin_draw(&mut self) {
        let w = self.width_dip;
        let h = self.height_dip;
        self.begin_draw_region(0.0, w, h);
    }

    pub fn begin_draw_region(&mut self, crop_x_dip: f32, target_w_dip: f32, target_h_dip: f32) {
        let w_px = (target_w_dip * self.dpi_scale).round().max(1.0) as i32;
        let h_px = (target_h_dip * self.dpi_scale).round().max(1.0) as i32;
        if !self.dib.ensure(w_px, h_px) {
            return;
        }
        self.px_w = w_px as u32;
        self.px_h = h_px as u32;
        let rc = RECT {
            left: 0,
            top: 0,
            right: w_px,
            bottom: h_px,
        };
        unsafe {
            if self.dc.BindDC(self.dib.hdc, &rc).is_ok() {
                self.dc.SetDpi(96.0 * self.dpi_scale, 96.0 * self.dpi_scale);
                self.dc.BeginDraw();
                self.dc.SetTransform(&Matrix3x2::translation(-crop_x_dip, 0.0));
                self.dc.Clear(Some(&D2D1_COLOR_F::default()));
            }
        }
    }

    pub fn end_draw(&self) {
        unsafe {
            self.dc.SetTransform(&Matrix3x2::identity());
            let _ = self.dc.EndDraw(None, None);
        }
    }

    pub fn end_draw_live(&self, hwnd: HWND, screen_x: i32, screen_y: i32) {
        unsafe {
            self.dc.SetTransform(&Matrix3x2::identity());
            let _ = self.dc.EndDraw(None, None);
            if self.dib.hdc.is_invalid() || self.dib.w <= 0 || self.dib.h <= 0 {
                return;
            }
            let dst = POINT {
                x: screen_x,
                y: screen_y,
            };
            let sz = SIZE {
                cx: self.dib.w,
                cy: self.dib.h,
            };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&dst),
                Some(&sz),
                Some(self.dib.hdc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    pub fn save_offscreen_png(&self, out_path: &Path) -> windows::core::Result<()> {
        if self.dib.bits.is_null() || self.dib.w <= 0 || self.dib.h <= 0 {
            return Ok(());
        }
        let w = self.dib.w as u32;
        let h = self.dib.h as u32;
        let stride = w * 4;
        unsafe {
            let bgra = std::slice::from_raw_parts(self.dib.bits, (stride * h) as usize);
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
            frame.SetSize(w, h)?;
            let mut fmt = GUID_WICPixelFormat32bppPBGRA;
            frame.SetPixelFormat(&mut fmt)?;
            frame.WritePixels(h, stride, bgra)?;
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

        let (dw, dh, small_px) = downscale_pbgra(&pixels, w, h, 128);
        self.art_bmp = self.create_pbgra_bitmap(dw, dh, &small_px);

        let (bw, bh, mut blur_px) = downscale_pbgra(&small_px, dw, dh, 56);
        box_blur_pbgra(&mut blur_px, bw as usize, bh as usize, 4, 3);
        self.art_blurred_bmp = self.create_pbgra_bitmap(bw, bh, &blur_px);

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

    pub fn create_pbgra_bitmap(&self, w: u32, h: u32, pixels: &[u8]) -> Option<ID2D1Bitmap> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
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

    pub fn ensure_shelf_icon(&mut self, path: &Path) -> Option<ID2D1Bitmap> {
        if let Some(b) = self.shelf_icons.get(path) {
            return Some(b.clone());
        }
        let (w, h, px) = crate::services::shelf::extract_shell_icon_bgra(path, 64)?;
        let bmp = self.create_pbgra_bitmap(w, h, &px)?;
        if self.shelf_icons.len() > 32 {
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
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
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
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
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
        bmp: &ID2D1Bitmap,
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
            let params = D2D1_LAYER_PARAMETERS {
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
            self.dc.DrawBitmap(
                bmp,
                Some(&dst),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            self.dc.PopLayer();
            let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
        }
    }

    pub fn push_clip_geometry(&self, geom: &ID2D1Geometry, bounds: D2D_RECT_F) -> Option<ID2D1Layer> {
        unsafe {
            let layer = self.dc.CreateLayer(None).ok()?;
            let params = D2D1_LAYER_PARAMETERS {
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
        bmp: &ID2D1Bitmap,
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
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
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
            let params = D2D1_LAYER_PARAMETERS {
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
            if self.formats.len() > 64 {
                self.formats.clear();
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
        self.text_buf.clear();
        self.text_buf.extend(text.encode_utf16());
        unsafe {
            let Ok(layout): windows::core::Result<IDWriteTextLayout> =
                self.dwrite.CreateTextLayout(&self.text_buf, &fmt, 4096.0, 256.0)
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
        self.text_buf.clear();
        self.text_buf.extend(text.encode_utf16());
        self.set_brush(color);
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        unsafe {
            self.dc.DrawText(
                &self.text_buf,
                &fmt,
                &rect,
                &self.solid,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

fn downscale_pbgra(src: &[u8], sw: u32, sh: u32, max_dim: u32) -> (u32, u32, Vec<u8>) {
    if sw <= max_dim && sh <= max_dim {
        return (sw, sh, src.to_vec());
    }
    let scale = (max_dim as f32 / sw.max(1) as f32).min(max_dim as f32 / sh.max(1) as f32);
    let dw = ((sw as f32 * scale).round() as u32).max(1);
    let dh = ((sh as f32 * scale).round() as u32).max(1);
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    for dy in 0..dh {
        let sy0 = ((dy * sh) / dh).min(sh - 1);
        let sy1 = (((dy + 1) * sh) / dh).clamp(sy0 + 1, sh);
        for dx in 0..dw {
            let sx0 = ((dx * sw) / dw).min(sw - 1);
            let sx1 = (((dx + 1) * sw) / dw).clamp(sx0 + 1, sw);
            let mut sb = 0u32;
            let mut sg = 0u32;
            let mut sr = 0u32;
            let mut sa = 0u32;
            let mut cnt = 0u32;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = ((sy * sw + sx) * 4) as usize;
                    sb += src[i] as u32;
                    sg += src[i + 1] as u32;
                    sr += src[i + 2] as u32;
                    sa += src[i + 3] as u32;
                    cnt += 1;
                }
            }
            let cnt = cnt.max(1);
            let o = ((dy * dw + dx) * 4) as usize;
            dst[o] = (sb / cnt) as u8;
            dst[o + 1] = (sg / cnt) as u8;
            dst[o + 2] = (sr / cnt) as u8;
            dst[o + 3] = (sa / cnt) as u8;
        }
    }
    (dw, dh, dst)
}

fn box_blur_pbgra(buf: &mut [u8], w: usize, h: usize, radius: usize, passes: usize) {
    if w == 0 || h == 0 || radius == 0 {
        return;
    }
    let mut tmp = vec![0u8; buf.len()];
    let div = (radius * 2 + 1) as u32;
    for _ in 0..passes {
        for y in 0..h {
            let row = y * w * 4;
            for x in 0..w {
                let mut b = 0u32;
                let mut g = 0u32;
                let mut r = 0u32;
                let mut a = 0u32;
                for k in -(radius as isize)..=(radius as isize) {
                    let sx = (x as isize + k).clamp(0, w as isize - 1) as usize;
                    let idx = row + sx * 4;
                    b += buf[idx] as u32;
                    g += buf[idx + 1] as u32;
                    r += buf[idx + 2] as u32;
                    a += buf[idx + 3] as u32;
                }
                let out = row + x * 4;
                tmp[out] = (b / div) as u8;
                tmp[out + 1] = (g / div) as u8;
                tmp[out + 2] = (r / div) as u8;
                tmp[out + 3] = (a / div) as u8;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let mut b = 0u32;
                let mut g = 0u32;
                let mut r = 0u32;
                let mut a = 0u32;
                for k in -(radius as isize)..=(radius as isize) {
                    let sy = (y as isize + k).clamp(0, h as isize - 1) as usize;
                    let idx = (sy * w + x) * 4;
                    b += tmp[idx] as u32;
                    g += tmp[idx + 1] as u32;
                    r += tmp[idx + 2] as u32;
                    a += tmp[idx + 3] as u32;
                }
                let out = (y * w + x) * 4;
                buf[out] = (b / div) as u8;
                buf[out + 1] = (g / div) as u8;
                buf[out + 2] = (r / div) as u8;
                buf[out + 3] = (a / div) as u8;
            }
        }
    }
}

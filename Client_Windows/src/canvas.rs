//! Device-independent dimensions throughout. Only the native window boundary uses physical pixels.
use crate::{emoji, model::Photo};
#[path = "emoji/inline.rs"]
mod inline;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::{w, Interface, Result},
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
};
use windows_numerics::Vector2;
pub type Color = u32;
#[derive(Default, Copy, Clone, PartialEq)]
pub struct Rect(pub f32, pub f32, pub f32, pub f32);
impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
    fn raw(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.0,
            top: self.1,
            right: self.0 + self.2,
            bottom: self.1 + self.3,
        }
    }
    pub fn inset(self, d: f32) -> Self {
        Self(self.0 + d, self.1 + d, self.2 - 2. * d, self.3 - 2. * d)
    }
    pub fn shift(self, x: f32, y: f32) -> Self {
        Self(self.0 + x, self.1 + y, self.2, self.3)
    }
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub rail: Color,
    pub pane: Color,
    pub text: Color,
    pub dim: Color,
    pub sub: Color,
    pub line: Color,
    pub hot: Color,
    pub primary: Color,
    pub accent: Color,
    pub selected: Color,
    pub mine: Color,
    pub danger: Color,
    pub green: Color,
    pub shadow: Color,
}
impl Palette {
    pub fn avatar(self, id: i32) -> (Color, Color) {
        let tint = id.unsigned_abs() as usize % 6;
        if self.bg < 0x808080 {
            [
                (0x563858, 0xf8c2f2),
                (0x4c3e7d, 0xe1d7ff),
                (0x234d51, 0x99eadb),
                (0x5e4539, 0xffccad),
                (0x32496d, 0xb6dcff),
                (0x314f40, 0xb5edb9),
            ][tint]
        } else {
            [
                (0xfee1eb, 0x963b68),
                (0xd9d0ff, 0x4624a8),
                (0xd1f2ed, 0x10685c),
                (0xffe8d7, 0xa14c1a),
                (0xdaecff, 0x245797),
                (0xe1f1d7, 0x396925),
            ][tint]
        }
    }
    pub fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                bg: 0x191921,
                rail: 0x1e1d28,
                pane: 0x252530,
                text: 0xf5f4fe,
                dim: 0xbcbaca,
                sub: 0xa29faf,
                line: 0x3b394a,
                hot: 0x343340,
                primary: 0x764ade,
                accent: 0xc6afff,
                selected: 0x423460,
                mine: 0x513995,
                danger: 0xff9da5,
                green: 0x5bdcb0,
                shadow: 0x121219,
            }
        } else {
            Self {
                bg: 0xf6f7fb,
                rail: 0xf0eff8,
                pane: 0xffffff,
                text: 0x201e30,
                dim: 0x656479,
                sub: 0x7a7a8e,
                line: 0xe7e6ee,
                hot: 0xf4f3f9,
                primary: 0x4014b8,
                accent: 0x5125c6,
                selected: 0xede8ff,
                mine: 0xede7ff,
                danger: 0xba2748,
                green: 0x108361,
                shadow: 0xebeaf3,
            }
        }
    }
}
fn color(n: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((n >> 16) & 255) as f32 / 255.,
        g: ((n >> 8) & 255) as f32 / 255.,
        b: (n & 255) as f32 / 255.,
        a: 1.,
    }
}
pub fn bgr(n: Color) -> u32 {
    (n & 0xff) << 16 | (n & 0xff00) | n >> 16
}
#[derive(PartialEq, Eq, Hash, Clone, Copy)]
pub enum ImageKey {
    Profile(i32),
    Thumbnail(i64),
}
impl From<i32> for ImageKey {
    fn from(value: i32) -> Self {
        Self::Profile(value)
    }
}
pub struct Canvas {
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    dw: IDWriteFactory,
    fonts: RefCell<HashMap<(u32, u8), IDWriteTextFormat>>,
    bitmaps: RefCell<HashMap<ImageKey, ID2D1Bitmap>>,
    thumbs: RefCell<HashMap<i64, ID2D1BitmapBrush>>,
    glyphs: RefCell<HashMap<i32, ID2D1Bitmap>>,
}
pub const BRAND: i32 = i32::MIN;
pub const PREVIEW: i32 = i32::MIN + 1;
impl Canvas {
    pub fn new(raw: isize, dpi: f32, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let rt = factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: dpi,
                    dpiY: dpi,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: HWND(raw as _),
                    pixelSize: D2D_SIZE_U { width, height },
                    ..Default::default()
                },
            )?;
            Self::attach(rt.cast()?)
        }
    }
    fn attach(rt: ID2D1RenderTarget) -> Result<Self> {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let brush = rt.CreateSolidColorBrush(&color(0), None)?;
            let c = Self {
                rt,
                brush,
                dw,
                fonts: Default::default(),
                bitmaps: Default::default(),
                thumbs: Default::default(),
                glyphs: Default::default(),
            };
            c.upload(
                BRAND,
                &Photo {
                    width: 160,
                    height: 160,
                    pixels: crate::brand::logo(160),
                },
            );
            Ok(c)
        }
    }
    pub fn resize(&self, w: u32, h: u32, dpi: f32) -> Result<()> {
        unsafe {
            self.rt.SetDpi(dpi, dpi);
            self.rt
                .cast::<ID2D1HwndRenderTarget>()?
                .Resize(&D2D_SIZE_U {
                    width: w,
                    height: h,
                })
        }
    }
    pub fn begin(&self, bg: Color) {
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&color(bg)));
        }
    }
    pub fn end(&self) -> Result<()> {
        unsafe { self.rt.EndDraw(None, None) }
    }
    pub fn clip(&self, r: Rect) {
        unsafe {
            self.rt
                .PushAxisAlignedClip(&r.raw(), D2D1_ANTIALIAS_MODE_ALIASED)
        }
    }
    pub fn pop(&self) {
        unsafe { self.rt.PopAxisAlignedClip() }
    }
    pub fn fill(&self, r: Rect, radius: f32, tint: Color) {
        if r.2 <= 0. || r.3 <= 0. {
            return;
        }
        unsafe {
            self.brush.SetColor(&color(tint));
            if radius == 0. {
                self.rt.FillRectangle(&r.raw(), &self.brush)
            } else {
                self.rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: r.raw(),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &self.brush,
                )
            }
        }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, tint: Color) {
        unsafe {
            self.brush.SetColor(&color(tint));
            self.rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: x, Y: y },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                1.,
                None,
            )
        }
    }
    fn format(&self, size: u32, flags: u8) -> Result<IDWriteTextFormat> {
        let mut fonts = self.fonts.borrow_mut();
        if let Some(f) = fonts.get(&(size, flags)) {
            return Ok(f.clone());
        }
        unsafe {
            let face = if flags & 4 != 0 {
                w!("Segoe MDL2 Assets")
            } else {
                w!("Segoe UI")
            };
            let weight = if flags & 1 != 0 {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let font = self.dw.CreateTextFormat(
                face,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size as f32,
                w!("zh-CN"),
            )?;
            if flags & 2 != 0 {
                font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?
            } else if flags & 16 != 0 {
                font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?
            }
            if flags & 8 == 0 {
                font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&font) {
                    let _ = font.SetTrimming(&trim, &sign);
                }
            }
            fonts.insert((size, flags), font.clone());
            Ok(font)
        }
    }
    fn layout(
        &self,
        s: &str,
        size: u32,
        flags: u8,
        area: (f32, f32),
        spans: &[emoji::Span],
        paint: bool,
    ) -> Result<IDWriteTextLayout> {
        let font = self.format(size, flags)?;
        let layout = unsafe {
            self.dw.CreateTextLayout(
                &s.encode_utf16().collect::<Vec<_>>(),
                &font,
                area.0,
                area.1,
            )?
        };
        for span in spans {
            let image = if paint {
                let Some(bitmap) = self.glyph(span.id) else {
                    continue;
                };
                Some((self.rt.clone(), bitmap))
            } else {
                None
            };
            // Adjacent ranges sharing a COM object coalesce into a single glyph in DirectWrite.
            let object = inline::object(size, image);
            unsafe {
                layout.SetInlineObject(
                    &object,
                    DWRITE_TEXT_RANGE {
                        startPosition: span.start,
                        length: span.length,
                    },
                )?;
            }
        }
        Ok(layout)
    }
    pub fn measure(&self, s: &str, size: u32, max: f32) -> (f32, f32) {
        unsafe {
            if let Ok(layout) =
                self.layout(s, size, 8, (max.max(1.), 50000.), &emoji::spans(s), false)
            {
                let mut m = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut m).is_ok() {
                    return (
                        m.widthIncludingTrailingWhitespace.ceil().min(max),
                        m.height.ceil(),
                    );
                }
            }
        }
        (max, 22.)
    }
    fn draw(&self, r: Rect, s: &str, size: u32, tint: Color, flags: u8) {
        if s.is_empty() || r.2 < 1. || r.3 < 1. {
            return;
        }
        if let Ok(font) = self.format(size, flags) {
            unsafe {
                self.brush.SetColor(&color(tint));
                let options =
                    D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
                if flags & 4 == 0 {
                    let spans = emoji::spans(s);
                    if !spans.is_empty() {
                        if let Ok(layout) = self.layout(s, size, flags, (r.2, r.3), &spans, true) {
                            self.rt.DrawTextLayout(
                                Vector2 { X: r.0, Y: r.1 },
                                &layout,
                                &self.brush,
                                options,
                            );
                            return;
                        }
                    }
                }
                self.rt.DrawText(
                    &s.encode_utf16().collect::<Vec<_>>(),
                    &font,
                    &r.raw(),
                    &self.brush,
                    options,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }
    }
    pub fn text(&self, r: Rect, s: &str, size: u32, c: Color) {
        self.draw(r, s, size, c, 0)
    }
    pub fn bold(&self, r: Rect, s: &str, size: u32, c: Color) {
        self.draw(r, s, size, c, 1)
    }
    pub fn right(&self, r: Rect, s: &str, size: u32, c: Color) {
        self.draw(r, s, size, c, 16)
    }
    pub fn center(&self, r: Rect, s: &str, size: u32, c: Color) {
        self.draw(r, s, size, c, 3)
    }
    pub fn icon(&self, r: Rect, s: &str, size: u32, c: Color) {
        self.draw(r, s, size, c, 6)
    }
    pub fn body(&self, r: Rect, s: &str, size: u32, c: Color) {
        self.draw(r, s, size, c, 8)
    }
    fn glyph(&self, key: i32) -> Option<ID2D1Bitmap> {
        let mut glyphs = self.glyphs.borrow_mut();
        if let Some(bitmap) = glyphs.get(&key) {
            return Some(bitmap.clone());
        }
        let bitmap = self.bitmap(emoji::picture(key)?.as_ref())?;
        if glyphs.len() >= emoji::CAPACITY {
            glyphs.clear();
        }
        glyphs.insert(key, bitmap.clone());
        Some(bitmap)
    }
    pub fn emoji(&self, key: i32, bounds: Rect) {
        if let Some(bitmap) = self.glyph(key) {
            unsafe {
                self.rt.DrawBitmap(
                    &bitmap,
                    Some(&bounds.raw()),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                )
            }
        }
    }
    fn bitmap(&self, p: &Photo) -> Option<ID2D1Bitmap> {
        let desc = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.,
            dpiY: 96.,
        };
        if p.width == 0
            || p.height == 0
            || p.pixels.len() != p.width as usize * p.height as usize * 4
        {
            return None;
        }
        unsafe {
            self.rt.CreateBitmap(
                D2D_SIZE_U {
                    width: p.width,
                    height: p.height,
                },
                Some(p.pixels.as_ptr().cast()),
                p.width * 4,
                &desc,
            )
        }
        .ok()
    }
    pub fn upload(&self, id: impl Into<ImageKey>, p: &Photo) {
        if let Some(bitmap) = self.bitmap(p) {
            let id = id.into();
            if let ImageKey::Thumbnail(key) = id {
                if let Ok(brush) = unsafe { self.rt.CreateBitmapBrush(&bitmap, None, None) } {
                    self.thumbs.borrow_mut().insert(key, brush);
                }
            }
            self.bitmaps.borrow_mut().insert(id, bitmap);
        }
    }
    pub fn release(&self, id: impl Into<ImageKey>) {
        let id = id.into();
        self.bitmaps.borrow_mut().remove(&id);
        if let ImageKey::Thumbnail(key) = id {
            self.thumbs.borrow_mut().remove(&key);
        }
    }
    pub fn thumbnail(&self, id: i64, r: Rect) -> bool {
        let key = ImageKey::Thumbnail(id);
        let bitmaps = self.bitmaps.borrow();
        let Some(bitmap) = bitmaps.get(&key) else {
            return false;
        };
        let size = unsafe { bitmap.GetSize() };
        let scale = (r.2 / size.width).min(r.3 / size.height);
        let (w, h) = (scale * size.width, scale * size.height);
        let bounds = Rect(r.0 + (r.2 - w) * 0.5, r.1 + (r.3 - h) * 0.5, w, h);
        let thumbs = self.thumbs.borrow();
        let Some(brush) = thumbs.get(&id) else {
            return self.image(key, bounds);
        };
        unsafe {
            brush.SetTransform(&windows_numerics::Matrix3x2 {
                M11: scale,
                M22: scale,
                M31: bounds.0,
                M32: bounds.1,
                ..Default::default()
            });
            self.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: bounds.raw(),
                    radiusX: 9.,
                    radiusY: 9.,
                },
                brush,
            );
        }
        true
    }
    pub fn image(&self, id: impl Into<ImageKey>, r: Rect) -> bool {
        if let Some(bitmap) = self.bitmaps.borrow().get(&id.into()) {
            unsafe {
                self.rt.DrawBitmap(
                    bitmap,
                    Some(&r.raw()),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                )
            }
            true
        } else {
            false
        }
    }
    pub fn icon_mark(&self, r: Rect) {
        self.image(BRAND, r);
    }
}

#[cfg(test)]
pub fn render_offscreen(
    width: u32,
    height: u32,
    dpi: f32,
    background: Color,
    paint: impl FnOnce(&Canvas),
) -> Result<image::RgbaImage> {
    use windows::Win32::{Graphics::Imaging::*, System::Com::*};
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe {
        // Match the window thread so Rich Edit can keep its OLE objects between frames.
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let surface = wic.CreateBitmap(
            width,
            height,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnLoad,
        )?;
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let rt = d2d.CreateWicBitmapRenderTarget(
            &surface,
            &D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            },
        )?;
        let canvas = Canvas::attach(rt)?;
        canvas.begin(background);
        paint(&canvas);
        canvas.end()?;
        drop(canvas);
        let mut image = image::RgbaImage::new(width, height);
        surface.CopyPixels(std::ptr::null(), width * 4, image.as_mut())?;
        for pixel in image.pixels_mut() {
            pixel.0.swap(0, 2)
        }
        Ok(image)
    }
}

//! The terminal samples a small preview. Export always uses the selected source pixels.
use super::*;
use crate::attachment;
use crossterm::style::Color;
use image::{
    codecs::jpeg::JpegEncoder, imageops, DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage,
};
use std::{io::Cursor, path::Path, sync::Arc};

const OUTPUT: u32 = 512;
const MAX_PIXELS: u64 = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Square {
    x: u32,
    y: u32,
    side: u32,
}

impl Square {
    fn centered(w: u32, h: u32) -> Self {
        let side = w.min(h);
        Self {
            x: (w - side) / 2,
            y: (h - side) / 2,
            side,
        }
    }

    fn adjust(&mut self, key: KeyEvent, w: u32, h: u32) {
        let fine = key.modifiers.contains(Mods::SHIFT);
        let step = if fine { 1 } else { (self.side / 24).max(1) };
        match key.code {
            Key::Up => self.y = self.y.saturating_sub(step),
            Key::Down => self.y = (self.y + step).min(h - self.side),
            Key::Left => self.x = self.x.saturating_sub(step),
            Key::Right => self.x = (self.x + step).min(w - self.side),
            Key::Char('r' | 'R') | Key::Home => *self = Self::centered(w, h),
            Key::Char('+' | '=' | '-' | '_') => {
                let max = w.min(h);
                let delta = self.side.div_ceil(8);
                let side = if matches!(key.code, Key::Char('+' | '=')) {
                    self.side.saturating_sub(delta).max(max.min(16))
                } else {
                    (self.side + delta).min(max)
                };
                self.x = (2 * self.x + self.side).saturating_sub(side) / 2;
                self.y = (2 * self.y + self.side).saturating_sub(side) / 2;
                self.x = self.x.min(w - side);
                self.y = self.y.min(h - side);
                self.side = side;
            }
            _ => {}
        }
    }
}

pub(super) struct Crop {
    source: Arc<RgbImage>,
    preview: RgbImage,
    area: Square,
}

impl Crop {
    pub(super) fn load(path: &Path) -> Result<Self, &'static str> {
        let bytes = attachment::read_local(path)?;
        let bad = t::invalid_photo();
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| bad)?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        limits.max_alloc = Some(192 * 1024 * 1024);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().map_err(|_| bad)?;
        let (w, h) = decoder.dimensions();
        if w == 0
            || h == 0
            || u64::from(w) * u64::from(h) > MAX_PIXELS
            || decoder.total_bytes() > 192 * 1024 * 1024
        {
            return Err(t::photo_too_large());
        }
        let orientation = decoder.orientation().map_err(|_| bad)?;
        let mut photo = DynamicImage::from_decoder(decoder).map_err(|_| bad)?;
        photo.apply_orientation(orientation);
        let source = if photo.color().has_alpha() {
            let rgba = photo.into_rgba8();
            RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                let [r, g, b, a] = rgba.get_pixel(x, y).0;
                let blend = |v: u8| 255 - (u16::from(255 - v) * u16::from(a) / 255) as u8;
                image::Rgb([blend(r), blend(g), blend(b)])
            })
        } else {
            photo.into_rgb8()
        };
        Ok(Self::new(source))
    }

    fn new(source: RgbImage) -> Self {
        let (w, h) = source.dimensions();
        let longest = w.max(h);
        let preview = if longest <= 640 {
            source.clone()
        } else {
            imageops::thumbnail(
                &source,
                (w * 640 / longest).max(1),
                (h * 640 / longest).max(1),
            )
        };
        Self {
            source: Arc::new(source),
            preview,
            area: Square::centered(w, h),
        }
    }

    pub(super) fn adjust(&mut self, key: KeyEvent) {
        self.area
            .adjust(key, self.source.width(), self.source.height());
    }

    pub(super) async fn export(&self) -> io::Result<Result<Vec<u8>, &'static str>> {
        let source = self.source.clone();
        let Square { x, y, side } = self.area;
        Ok(tokio::task::spawn_blocking(move || {
            let region = imageops::crop_imm(source.as_ref(), x, y, side, side);
            let output = imageops::resize(&*region, OUTPUT, OUTPUT, imageops::FilterType::Lanczos3);
            let mut data = vec![];
            JpegEncoder::new_with_quality(&mut data, 90)
                .encode_image(&output)
                .map_err(|_| t::jpeg_error())?;
            Ok(data)
        })
        .await?)
    }

    pub(super) fn draw(&self, p: &mut Canvas, top: u16, rows: u16) -> io::Result<()> {
        let (w, h) = self.source.dimensions();
        let Square { x, y, side } = self.area;
        let cols = p.width.saturating_sub(2);
        let height = rows * 2;
        // Two source samples per cell approximate square pixels. Pan long photos as the frame moves.
        let scale = (f64::from(cols) / f64::from(w.min(side * 2)))
            .min(f64::from(height) / f64::from(h.min(side * 2)));
        let origin = |edge: u32, total: u32, cells: u16| {
            let span = f64::from(cells) / scale;
            let full = f64::from(total);
            if full <= span {
                (full - span) * 0.5
            } else {
                (f64::from(edge) + f64::from(side) * 0.5 - span * 0.5).clamp(0.0, full - span)
            }
        };
        let (sx, sy) = (origin(x, w, cols), origin(y, h, height));
        let color = |col: u16, row: u16| {
            let px = sx + (f64::from(col) + 0.5) / scale;
            let py = sy + (f64::from(row) + 0.5) / scale;
            if px < 0.0 || py < 0.0 || px >= f64::from(w) || py >= f64::from(h) {
                return BG;
            }
            let (a, b) = (px as u32, py as u32);
            let inside = (x..x + side).contains(&a) && (y..y + side).contains(&b);
            let [r, g, b] = if scale > f64::from(self.preview.width()) / f64::from(w) {
                self.source.get_pixel(a, b)
            } else {
                self.preview
                    .get_pixel(a * self.preview.width() / w, b * self.preview.height() / h)
            }
            .0;
            let f = if inside { 1 } else { 3 };
            Color::Rgb {
                r: r / f,
                g: g / f,
                b: b / f,
            }
        };
        for row in 0..rows {
            for col in 0..cols {
                p.label(
                    1 + col,
                    top + row,
                    color(col, row * 2),
                    color(col, row * 2 + 1),
                    "▀",
                )?;
            }
        }
        let left = 1 + (((f64::from(x) - sx) * scale).round() as u16).min(cols - 2);
        let right = 1
            + (((f64::from(x + side) - sx) * scale).round() as u16)
                .saturating_sub(1)
                .min(cols - 1);
        let upper = top + (((f64::from(y) - sy) * scale / 2.0).round() as u16).min(rows - 2);
        let lower = top
            + (((f64::from(y + side) - sy) * scale / 2.0).round() as u16)
                .saturating_sub(1)
                .min(rows - 1);
        let bar = "─".repeat(usize::from(right.saturating_sub(left + 1)));
        p.label(left, upper, MINT, BG, &format!("┌{bar}┐"))?;
        p.label(left, lower, MINT, BG, &format!("└{bar}┘"))?;
        for row in upper + 1..lower {
            p.label(left, row, MINT, BG, "│")?;
            p.label(right, row, MINT, BG, "│")?;
        }
        p.line(
            top + rows,
            SKY,
            BG,
            &format!("x{x} y{y}   {side}×{side} → 512×512"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(code: Key) -> KeyEvent {
        KeyEvent::new(code, Mods::NONE)
    }

    #[test]
    fn crop_stays_inside_portraits_landscapes_and_tiny_images() {
        for (w, h) in [
            (13, 1),
            (1, 1),
            (1, 16384),
            (1200, 200),
            (500, 900),
            (32, 32),
        ] {
            let mut area = Square::centered(w, h);
            let initial = area;
            for code in [
                Key::Char('+'),
                Key::Right,
                Key::Down,
                Key::Char('-'),
                Key::Left,
                Key::Up,
            ] {
                for _ in 0..200 {
                    area.adjust(key(code), w, h);
                    assert!(area.side > 0 && area.x + area.side <= w && area.y + area.side <= h);
                }
            }
            area.adjust(key(Key::Char('r')), w, h);
            assert_eq!(area, initial);
        }
    }

    #[test]
    fn shift_arrows_move_exactly_one_source_pixel() {
        let mut area = Square::centered(1200, 800);
        area.adjust(key(Key::Char('+')), 1200, 800);
        let start = area;
        area.adjust(KeyEvent::new(Key::Right, Mods::SHIFT), 1200, 800);
        area.adjust(KeyEvent::new(Key::Up, Mods::SHIFT), 1200, 800);
        assert_eq!(
            (area.x, area.y, area.side),
            (start.x + 1, start.y - 1, start.side)
        );
    }

    #[tokio::test]
    async fn output_uses_the_chosen_pixels_and_not_the_display_thumbnail() {
        let mut photo = Crop::new(RgbImage::from_fn(1000, 200, |x, _| {
            image::Rgb(if x > 700 { [220, 5, 5] } else { [5, 5, 220] })
        }));
        for _ in 0..80 {
            photo.adjust(key(Key::Right));
        }
        photo.draw(&mut Canvas::new(39, 16), 2, 6).unwrap();
        let data = photo.export().await.unwrap().unwrap();
        let output = image::load_from_memory(&data).unwrap().to_rgb8();
        assert_eq!(output.dimensions(), (512, 512));
        assert!(output.get_pixel(256, 256)[0] > 200);
    }
}

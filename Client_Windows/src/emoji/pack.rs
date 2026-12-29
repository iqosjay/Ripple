//! EPK3 reader for Ripple's bundled Telegram Android pack. See emoji/NOTICE.txt and LICENSE.
//! All record offsets refer to the immutable, compiled-in asset, never to chat or network data.
use crate::model::Photo;
use flate2::read::DeflateDecoder;
use image::{imageops, RgbaImage};
use std::io::Read;

macro_rules! asset {
    ($name:expr) => {
        include_bytes!(concat!(
            "../../../Client_Android/app/src/main/assets/emoji/",
            $name
        ))
    };
}
const PACK: &[u8] = asset!("emoji.pack");
const SIDE: usize = 64;
const PIXELS: usize = SIDE * SIDE;

fn u16_at(buf: &[u8], i: usize) -> usize {
    u16::from_le_bytes([buf[i], buf[i + 1]]) as usize
}
fn u32_at(buf: &[u8], i: usize) -> usize {
    u32::from_le_bytes(buf[i..i + 4].try_into().unwrap()) as usize
}

struct Record {
    entry: &'static [u8],
    data: &'static [u8],
}
impl Record {
    fn at(index: usize) -> Option<Self> {
        if index >= u32_at(PACK, 16) {
            return None;
        }
        let start = 32 + index * 20;
        let entry = PACK.get(start..start + 20)?;
        let offset = u32_at(entry, 4);
        let data = PACK.get(offset..offset + u16_at(entry, 8))?;
        Some(Self { entry, data })
    }
    fn find(key: usize, masks: bool) -> Option<Self> {
        let split = u32_at(PACK, 20);
        let (mut lo, mut hi) = if masks {
            (split, u32_at(PACK, 16))
        } else {
            (0, split)
        };
        while lo < hi {
            let mid = (lo + hi) / 2;
            let row = Self::at(mid)?;
            match u16_at(row.entry, 0).cmp(&key) {
                std::cmp::Ordering::Equal => return Some(row),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        None
    }
    fn colors(&self) -> usize {
        u16_at(self.entry, 14)
    }
    fn components(&self) -> usize {
        self.colors() * (self.entry[18] & 127) as usize
    }
    fn palette_size(&self) -> usize {
        if self.entry[18] & 128 != 0 {
            u16_at(self.data, 0) + 2
        } else if self.entry[19] & 1 != 0 {
            (self.components() * 7).div_ceil(8)
        } else {
            self.components()
        }
    }
    fn palette(&self) -> Option<Vec<[u8; 4]>> {
        let mut table = self.data.get(..self.palette_size())?.to_vec();
        if self.entry[18] & 128 != 0 {
            table = inflate(&table[2..], 1024)?;
        }
        if self.entry[19] & 1 != 0 {
            table.push(0);
            table = (0..self.components())
                .map(|i| {
                    let bit = i * 7;
                    let v = ((u16_at(&table, bit / 8) >> (bit % 8)) & 127) as u8;
                    (v << 1) | (v >> 6)
                })
                .collect();
        }
        let colors = match self.entry[18] & 127 {
            0 => (0..=255).map(|v| [v, v, v, 255]).collect(),
            1 => table.into_iter().map(|v| [v, v, v, 255]).collect(),
            channels @ (3 | 4) => table
                .chunks_exact(channels as usize)
                .map(|c| [c[0], c[1], c[2], c.get(3).copied().unwrap_or(255)])
                .collect(),
            _ => return None,
        };
        Some(colors)
    }
    fn root(&self, position: usize) -> Option<(Vec<u8>, usize)> {
        let row = Self::at(u16_at(self.entry, position))?;
        if row.entry[17] != 0 {
            return None;
        }
        Some((row.indices()?, row.colors()))
    }
    fn indices(&self) -> Option<Vec<u8>> {
        let prediction = self.entry[17];
        let (a, na) = if prediction != 0 {
            self.root(10)?
        } else {
            (vec![], 0)
        };
        let (b, nb) = if matches!(prediction, 3 | 5 | 6) {
            self.root(12)?
        } else {
            (vec![], 0)
        };
        let ta = self.entry[19] >> 1;
        let tb = self.entry[19] >> 4;
        if prediction == 4 {
            return Some((0..PIXELS).map(|i| a[source(i, ta)]).collect());
        }
        let mut data = self.data.get(self.palette_size()..)?;
        let cut = if matches!(prediction, 5 | 6) {
            let (&x, rest) = data.split_first()?;
            data = rest;
            x as usize
        } else {
            SIDE / 2
        };
        let lookup = na + nb;
        let (lut, mut result) = match self.entry[16] {
            0 => {
                let mut all = inflate(data, PIXELS + lookup)?;
                let map = all.split_off(lookup);
                (all, map)
            }
            1 => {
                let (lut, bits) = data.split_at_checked(lookup)?;
                let map = webp(bits)?.pixels().map(|pixel| pixel[2]).collect();
                (lut.to_vec(), map)
            }
            _ => return None,
        };
        if result.len() != PIXELS {
            return None;
        }
        if prediction != 0 {
            for (i, v) in result.iter_mut().enumerate() {
                let pos = if prediction == 6 { i / SIDE } else { i % SIDE };
                let index = if nb == 0 || pos < cut {
                    a[source(i, ta)] as usize
                } else {
                    na + b[source(i, tb)] as usize
                };
                let reference = *lut.get(index)?;
                *v = if prediction == 1 {
                    *v ^ reference
                } else {
                    v.wrapping_add(reference)
                };
            }
        }
        Some(result)
    }
    fn rgba(&self) -> Option<RgbaImage> {
        match self.entry[16] {
            2 => webp(self.data),
            3 => image::load_from_memory(self.data)
                .ok()
                .map(|v| v.into_rgba8()),
            _ => {
                let palette = self.palette()?;
                let mut pixels = RgbaImage::new(SIDE as u32, SIDE as u32);
                for (p, index) in pixels.pixels_mut().zip(self.indices()?) {
                    p.0 = *palette.get(index as usize)?;
                }
                Some(pixels)
            }
        }
    }
}

fn source(i: usize, transform: u8) -> usize {
    let mut x = i % SIDE;
    let mut y = i / SIDE;
    if transform & 1 != 0 {
        x = SIDE - 1 - x;
    }
    if transform & 2 != 0 {
        y = SIDE - 1 - y;
    }
    if transform & 4 != 0 {
        x * SIDE + y
    } else {
        y * SIDE + x
    }
}

fn inflate(data: &[u8], max: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(max);
    DeflateDecoder::new(data)
        .take(max as u64 + 1)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() <= max).then_some(out)
}

fn webp(bits: &[u8]) -> Option<RgbaImage> {
    let size = bits.len() as u32;
    let mut data = Vec::with_capacity(bits.len() + 21);
    data.extend(b"RIFF");
    data.extend((12 + size + (size & 1)).to_le_bytes());
    data.extend(b"WEBPVP8L");
    data.extend(size.to_le_bytes());
    data.extend(bits);
    if size & 1 != 0 {
        data.push(0);
    }
    image::load_from_memory_with_format(&data, image::ImageFormat::WebP)
        .ok()
        .map(|v| v.into_rgba8())
}

fn handshake(tones: usize) -> Option<RgbaImage> {
    macro_rules! pair {
        ($tone:literal) => {
            [
                asset!(concat!("compound/0_", $tone, "_0.png")) as &[u8],
                asset!(concat!("compound/0_", $tone, "_1.png")) as &[u8],
            ]
        };
    }
    const HANDS: [[&[u8]; 2]; 6] = [
        pair!("-1"),
        pair!("0"),
        pair!("1"),
        pair!("2"),
        pair!("3"),
        pair!("4"),
    ];
    let mut left = image::load_from_memory(HANDS.get(tones / 6)?[0])
        .ok()?
        .into_rgba8();
    let right = image::load_from_memory(HANDS[tones % 6][1])
        .ok()?
        .into_rgba8();
    imageops::overlay(&mut left, &right, 0, 0);
    Some(left)
}

fn pixels(id: i32) -> Option<RgbaImage> {
    Some(if id < 0 {
        handshake((-1 - id) as usize)?
    } else {
        let row = Record::find(id as usize & 0xffff, false)?;
        let mut image = row.rgba()?;
        let mask = u16_at(row.entry, 2);
        if mask != 0xffff {
            let mask = Record::find(mask, true)?.rgba()?;
            for (p, m) in image.pixels_mut().zip(mask.pixels()) {
                p[3] = ((p[3] as u16 * m[2] as u16 + 127) / 255) as u8;
            }
        }
        if id & 0x10000 != 0 {
            imageops::flip_horizontal_in_place(&mut image);
        }
        image
    })
}

pub(crate) fn png(id: i32) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let image = pixels(id)?;
    let mut buffer = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buffer)
        .write_image(
            &image,
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(buffer)
}

pub(super) fn decode(id: i32) -> Option<Photo> {
    let image = pixels(id)?;
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        let alpha = p[3] as u16;
        for v in &mut p[..3] {
            *v = ((*v as u16 * alpha + 127) / 255) as u8;
        }
    }
    Some(Photo {
        width,
        height,
        pixels,
    })
}

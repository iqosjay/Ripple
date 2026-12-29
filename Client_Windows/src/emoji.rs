//! The Android index is the only catalog. Messages, drafts and clipboard data stay Unicode.
use crate::model::Photo;
use std::{borrow::Cow, cell::RefCell, collections::HashMap, rc::Rc, sync::LazyLock};
use unicode_segmentation::UnicodeSegmentation;

mod pack;
pub(crate) use pack::png;

const INDEX: &str = include_str!("../../Client_Android/app/src/main/assets/emoji/index.tsv");
pub const CAPACITY: usize = 384;

pub struct Group {
    pub category: usize,
    pub choices: Vec<(&'static str, i32)>,
}

pub struct Catalog {
    images: HashMap<Cow<'static, str>, i32>,
    pub groups: Vec<Group>,
    pub starts: Vec<usize>,
}

fn normalized(symbol: &str) -> Cow<'_, str> {
    if symbol.contains('\u{fe0f}') {
        symbol.replace('\u{fe0f}', "").into()
    } else {
        symbol.into()
    }
}

pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut images = HashMap::new();
    let mut groups = Vec::new();
    let mut starts = Vec::new();
    for line in INDEX.lines() {
        let mut columns = line.split('\t');
        let category = columns.next().unwrap().parse().unwrap();
        if category == starts.len() {
            starts.push(groups.len());
        }
        let mut choices = Vec::new();
        while let Some(symbol) = columns.next() {
            let id = columns.next().unwrap().parse().unwrap();
            images.insert(normalized(symbol), id);
            choices.push((symbol, id));
        }
        groups.push(Group { category, choices });
    }
    let tones = ["", "🏻", "🏼", "🏽", "🏾", "🏿"];
    for (i, a) in tones.iter().enumerate() {
        for (j, b) in tones.iter().enumerate() {
            images.insert(
                format!("🫱{a}\u{200d}🫲{b}").into(),
                -1 - (6 * i + j) as i32,
            );
        }
    }
    Catalog {
        images,
        groups,
        starts,
    }
});

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: u32,
    pub length: u32,
    pub id: i32,
}

// Both DirectWrite and RichEdit use UTF-16 offsets. Never replace a prefix of an unknown sequence.
pub fn spans(s: &str) -> Vec<Span> {
    if s.is_ascii() {
        return Vec::new();
    }
    let mut offset = 0;
    let mut out = Vec::new();
    for cluster in s.graphemes(true) {
        let length = cluster.encode_utf16().count() as u32;
        if !cluster.is_ascii() {
            if let Some(&id) = CATALOG.images.get(normalized(cluster).as_ref()) {
                out.push(Span {
                    start: offset,
                    length,
                    id,
                });
            }
        }
        offset += length;
    }
    out
}

thread_local! {
    static IMAGES: RefCell<HashMap<i32, Rc<Photo>>> = RefCell::default();
}

pub fn picture(id: i32) -> Option<Rc<Photo>> {
    IMAGES.with_borrow_mut(|cache| {
        if let Some(photo) = cache.get(&id) {
            return Some(photo.clone());
        }
        let photo = Rc::new(pack::decode(id)?);
        if cache.len() >= CAPACITY {
            cache.clear();
        }
        cache.insert(id, photo.clone());
        Some(photo)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_graphemes_keep_utf16_positions() {
        let value = "字a❤️👩🏽‍💻🇨🇳1️⃣!🤔";
        let spans = spans(value);
        assert_eq!(
            spans
                .iter()
                .map(|s| (s.start, s.length))
                .collect::<Vec<_>>(),
            [(2, 2), (4, 7), (11, 4), (15, 3), (19, 2)]
        );
        assert_eq!(spans[0].id, CATALOG.images["❤"]);
        assert!(super::spans("A❤︎😀‍😀").is_empty());
        assert_eq!(super::spans("🫱🏻‍🫲🏿")[0].id, -12);
    }

    #[test]
    fn entire_catalog_resolves_to_pixels() {
        assert_eq!(CATALOG.starts.len(), 8);
        assert_eq!(CATALOG.groups.len(), 1894);
        let mut seen = std::collections::HashSet::new();
        for group in &CATALOG.groups {
            for &(text, id) in &group.choices {
                assert_eq!(spans(text).first().map(|s| s.id), Some(id), "{text}");
                seen.insert(id);
            }
        }
        seen.extend(-36..0);
        for id in seen {
            let photo = picture(id).unwrap_or_else(|| panic!("undecodable image {id}"));
            assert_eq!(photo.width, photo.height);
            assert!(photo.pixels.chunks_exact(4).any(|p| p[3] != 0), "{id}");
        }
    }
}

//! Native RichEdit image blobs carry the exact original grapheme as alternate text.
use super::*;
use crate::emoji::{self, Span};
use std::mem::ManuallyDrop;
use windows::Win32::{
    System::Com::IStream,
    UI::Controls::RichEdit::{
        tomTextize, ITextDocument, ITextRange2, EM_GETOLEINTERFACE, EM_INSERTIMAGE,
        RICHEDIT_IMAGE_PARAMETERS,
    },
};
use windows_core::{IUnknown, Interface, PCWSTR};

pub(super) struct Document {
    h: HWND,
    tom: ITextDocument,
    images: HashMap<i32, Vec<u8>>,
}

impl Document {
    pub(super) fn open(h: HWND) -> Option<Self> {
        unsafe {
            let mut ptr = ptr::null_mut::<std::ffi::c_void>();
            SendMessageW(h, EM_GETOLEINTERFACE, 0, (&mut ptr as *mut *mut _) as isize);
            if ptr.is_null() {
                return None;
            }
            let tom = IUnknown::from_raw(ptr).cast::<ITextDocument>().ok()?;
            let doc = Self {
                h,
                tom,
                images: HashMap::new(),
            };
            doc.text()?;
            Some(doc)
        }
    }

    fn read(&self, start: u32, end: u32, flags: i32) -> Option<String> {
        unsafe {
            let range = self
                .tom
                .Range(start as i32, end as i32)
                .ok()?
                .cast::<ITextRange2>()
                .ok()?;
            let value = range.GetText2(flags).ok()?;
            String::from_utf16(&value).ok()
        }
    }

    pub(super) fn text(&self) -> Option<String> {
        self.selected((0, i32::MAX as u32))
    }

    pub(super) fn edited(&self, raw: String, previous: &str) -> Option<String> {
        if !raw.contains('\u{fffc}') {
            return Some(raw);
        }
        // A selector or skin tone combining with U+FFFC causes TOM to flatten its alt text
        // to a space. User edits can remove images, but only we can insert or reorder them.
        let spans = emoji::spans(previous);
        if spans.len() != raw.matches('\u{fffc}').count() {
            return self.text();
        }
        let units: Vec<_> = previous.encode_utf16().collect();
        let mut split = raw.split('\u{fffc}');
        let mut result = split.next()?.to_owned();
        for (span, part) in spans.into_iter().zip(split) {
            let range = span.start as usize..(span.start + span.length) as usize;
            result.push_str(&String::from_utf16(&units[range]).ok()?);
            result.push_str(part);
        }
        Some(result)
    }

    pub(super) fn selected(&self, (start, end): Selection) -> Option<String> {
        self.read(start, end, tomTextize.0)
    }

    pub(super) fn replace(&self, (start, end): Selection, text: &str) -> Option<()> {
        // WM_SETTEXT and EM_REPLACESEL can parse a literal RTF prefix. TOM SetText cannot.
        unsafe {
            let range = self.tom.Range(start as i32, end as i32).ok()?;
            range.SetText(&windows_core::BSTR::from(text)).ok()?;
            let caret = range.GetEnd().ok()? as u32;
            select(self.h, (caret, caret));
        }
        Some(())
    }

    pub(super) fn replace_all(&self, text: &str) {
        self.replace((0, i32::MAX as u32), text);
    }

    pub(super) fn raw(&self) -> Option<String> {
        // Unexpanded text contains one U+FFFC per image and the implicit final paragraph.
        let mut raw = self.read(0, i32::MAX as u32, 0)?;
        if raw.ends_with('\r') {
            raw.pop();
        }
        Some(raw)
    }

    fn embed(&mut self, id: i32, alt: &[u16]) -> bool {
        if self.images.len() >= emoji::CAPACITY {
            self.images.clear();
        }
        let png = match self.images.entry(id) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let Some(data) = emoji::png(id) else {
                    return false;
                };
                e.insert(data)
            }
        };
        let alt: Vec<u16> = alt.iter().copied().chain([0]).collect();
        unsafe {
            let stream = SHCreateMemStream(png.as_ptr(), png.len() as u32);
            if stream.is_null() {
                return false;
            }
            // HIMETRIC dimensions give about 20 DIPs with a 4-DIP descent at any DPI.
            let params = RICHEDIT_IMAGE_PARAMETERS {
                xWidth: 529,
                yHeight: 529,
                Ascent: 423,
                Type: TA_BASELINE as i32,
                pwszAlternateText: PCWSTR(alt.as_ptr()),
                pIStream: ManuallyDrop::new(Some(IStream::from_raw(stream))),
            };
            let status = SendMessageW(self.h, EM_INSERTIMAGE, 0, (&params as *const _) as isize);
            drop(ManuallyDrop::into_inner(params.pIStream));
            status == 0
        }
    }

    pub(super) fn decorate(&mut self, text: &str) {
        let Some(raw) = self.raw() else { return };
        let mut range = selection(self.h);
        let spans = emoji::spans(&raw);
        let changes = if raw.contains('\u{fffc}') {
            let expanded = emoji::spans(text);
            if collapsed(&raw, &spans) != collapsed(text, &expanded) {
                // An IME may add a modifier or a joiner to an already embedded emoji.
                // Re-segment the Unicode source, retaining logical caret positions.
                let offset = |at| {
                    self.selected((0, at))
                        .map(|s| s.encode_utf16().count() as u32)
                };
                let (Some(start), Some(end)) = (offset(range.0), offset(range.1)) else {
                    return;
                };
                range = (start, end);
                Some((text, expanded))
            } else {
                None
            }
        } else {
            None
        };
        if changes.is_none() && spans.is_empty() {
            return;
        }
        let h = self.h;
        // The parent already received the original edit. Don't emit a notification per image.
        let mask = unsafe { SendMessageW(h, EM_SETEVENTMASK, 0, 0) };
        let (source, spans) = if let Some(update) = changes {
            self.replace_all(text);
            update
        } else {
            (raw.as_str(), spans)
        };
        let units: Vec<_> = source.encode_utf16().collect();
        for Span { start, length, id } in spans.into_iter().rev() {
            let end = start + length;
            select(h, (start, end));
            let symbol = &units[start as usize..end as usize];
            if !self.embed(id, symbol) {
                // Insertion can fail after removing the selection. Never lose authored text.
                self.replace_all(text);
                range = (u32::MAX, u32::MAX);
                break;
            }
            for at in [&mut range.0, &mut range.1] {
                if *at > start {
                    *at = (*at).max(end) - length + 1;
                }
            }
        }
        select(h, range);
        unsafe {
            SendMessageW(h, EM_SETEVENTMASK, 0, mask);
        }
    }
}

fn collapsed(text: &str, spans: &[Span]) -> Vec<u16> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut output = Vec::with_capacity(units.len());
    let mut from = 0;
    for span in spans {
        output.extend_from_slice(&units[from..span.start as usize]);
        output.push(0xfffc);
        from = (span.start + span.length) as usize;
    }
    output.extend_from_slice(&units[from..]);
    output
}

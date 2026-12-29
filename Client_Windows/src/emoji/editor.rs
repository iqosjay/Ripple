//! Native rich text is an editor detail. Drafts, clipboard text and RPCs use Unicode.
use super::*;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
};
use windows::Win32::UI::Controls::RichEdit::{
    EM_CANREDO, EM_PASTESPECIAL, EM_REDO, EM_SETUNDOLIMIT, ES_NOOLEDRAGDROP,
};
use windows_sys::Win32::UI::Controls::{EM_CANUNDO, EM_GETSEL, EM_UNDO};

#[path = "document.rs"]
mod document;
#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
use document::Document;

pub(super) const NO_OLE_DROP: i32 = ES_NOOLEDRAGDROP as i32;
const LIMIT: usize = 4096;
type Selection = (u32, u32);

struct Snapshot {
    text: String,
    selection: Selection,
}

struct Editor {
    doc: Document,
    text: String,
    rendered: String,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    composing: bool,
    pending_pair: Option<Selection>,
}

thread_local! {
    // Child windows can synchronously re-enter their subclass through RichEdit notifications.
    static EDITORS: RefCell<HashMap<HWND, Rc<RefCell<Editor>>>> = RefCell::default();
}

fn editor(h: HWND) -> Option<Rc<RefCell<Editor>>> {
    EDITORS.with_borrow(|map| map.get(&h).cloned())
}

pub(super) fn attach(h: HWND) -> bool {
    let Some(doc) = Document::open(h) else {
        return false;
    };
    unsafe {
        if SetWindowSubclass(h, Some(procedure), 1, 0) == 0 {
            return false;
        }
        // Native undo splits a selection replacement and its image insertion into two edits.
        SendMessageW(h, EM_SETUNDOLIMIT, 0, 0);
    }
    let state = Editor {
        doc,
        text: String::new(),
        rendered: String::new(),
        undo: VecDeque::new(),
        redo: Vec::new(),
        composing: false,
        pending_pair: None,
    };
    EDITORS.with_borrow_mut(|map| map.insert(h, Rc::new(RefCell::new(state))));
    true
}

fn selection(h: HWND) -> Selection {
    let (mut start, mut end) = (0u32, 0u32);
    unsafe {
        SendMessageW(
            h,
            EM_GETSEL,
            (&mut start as *mut u32) as usize,
            (&mut end as *mut u32) as isize,
        );
    }
    (start, end)
}

fn select(h: HWND, (start, end): Selection) {
    unsafe {
        SendMessageW(h, EM_SETSEL, start as usize, end as isize);
    }
}

pub(super) fn set(h: HWND, text: &str) {
    let Some(state) = editor(h) else { return };
    let mut e = state.borrow_mut();
    e.undo.clear();
    e.redo.clear();
    e.composing = false;
    e.pending_pair = None;
    e.rendered.clear();
    e.text.clear();
    e.doc.replace_all(text);
    if let Some(text) = e.doc.text() {
        e.doc.decorate(&text);
        e.text = text;
        e.rendered = e.doc.raw().unwrap_or_default();
    }
}

pub(super) fn insert(h: HWND, text: &str) {
    let Some(state) = editor(h) else { return };
    let mut e = state.borrow_mut();
    let range = selection(h);
    e.doc.replace(range, text);
    e.sync(h, range);
}

pub(super) fn content(h: HWND) -> String {
    let Some(state) = editor(h) else {
        return String::new();
    };
    let mut e = state.borrow_mut();
    if !e.composing {
        // TSF can commit directly to the native document and only send EN_CHANGE.
        e.sync(h, selection(h));
    }
    e.text.replace('\r', "\n")
}

impl Editor {
    fn sync(&mut self, h: HWND, before: Selection) {
        let Some(raw) = self.doc.raw() else { return };
        if raw == self.rendered {
            return;
        }
        let Some(text) = self.doc.edited(raw, &self.text) else {
            return;
        };
        if text != self.text {
            if text.encode_utf16().count() > LIMIT {
                self.doc.replace_all(&self.text);
                self.doc.decorate(&self.text);
                select(h, before);
                return;
            }
            if self.undo.len() == 100 {
                self.undo.pop_front();
            }
            self.undo.push_back(Snapshot {
                text: std::mem::replace(&mut self.text, text),
                selection: before,
            });
            self.redo.clear();
        }
        // Replacing an image with the same Unicode changes the rich document only.
        self.doc.decorate(&self.text);
        self.rendered = self.doc.raw().unwrap_or_default();
    }

    fn undo(&mut self, h: HWND, redo: bool) -> isize {
        let Some(target) = (if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        }) else {
            return 0;
        };
        let current = Snapshot {
            text: std::mem::replace(&mut self.text, target.text),
            selection: selection(h),
        };
        if redo {
            self.undo.push_back(current);
        } else {
            self.redo.push(current);
        }
        self.doc.replace_all(&self.text);
        self.doc.decorate(&self.text);
        self.rendered = self.doc.raw().unwrap_or_default();
        select(h, target.selection);
        1
    }

    fn clipboard(&self, h: HWND, message: u32) {
        if message == WM_PASTE {
            // The built-in rich text paste path can insert RTF, HTML or embedded OLE objects.
            if let Some(text) = clipboard_text(h) {
                self.doc.replace(selection(h), &text);
            }
        } else if let Some(text) = self.doc.selected(selection(h)) {
            if !text.is_empty() && copy_text(h, &text.replace('\r', "\r\n")) && message == WM_CUT {
                self.doc.replace(selection(h), "");
            }
        }
    }
}

fn clipboard_text(h: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(h) == 0 {
            return None;
        }
        let data = GetClipboardData(13);
        let mut text = None;
        if !data.is_null() {
            let len = (GlobalSize(data) / 2).min(LIMIT * 2 + 1);
            let p = GlobalLock(data);
            if !p.is_null() {
                let units = std::slice::from_raw_parts(p.cast::<u16>(), len);
                if let Some(end) = units.iter().position(|&u| u == 0) {
                    text = String::from_utf16(&units[..end]).ok();
                }
                GlobalUnlock(data);
            }
        }
        CloseClipboard();
        text
    }
}

unsafe extern "system" fn procedure(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(procedure), id);
        EDITORS.with_borrow_mut(|map| map.remove(&h));
        return DefSubclassProc(h, msg, w, l);
    }
    let Some(state) = editor(h) else {
        return DefSubclassProc(h, msg, w, l);
    };
    let Ok(mut e) = state.try_borrow_mut() else {
        return DefSubclassProc(h, msg, w, l);
    };
    if msg == WM_IME_STARTCOMPOSITION {
        e.composing = true;
    }
    if msg == WM_IME_ENDCOMPOSITION {
        e.composing = false;
    }
    let action = match msg {
        WM_CHAR if down(VK_CONTROL) && !down(VK_MENU) && matches!(w, 3 | 22 | 24 | 25 | 26) => {
            return 0
        }
        WM_KEYDOWN if down(VK_CONTROL) && !down(VK_MENU) => match w as u16 {
            VK_C | VK_INSERT => WM_COPY,
            VK_X => WM_CUT,
            VK_V => WM_PASTE,
            VK_Z if !down(VK_SHIFT) => WM_UNDO,
            VK_Y | VK_Z => EM_REDO,
            VK_B | VK_I | VK_U => return 0,
            _ => msg,
        },
        WM_KEYDOWN if down(VK_SHIFT) && w == VK_INSERT as usize => WM_PASTE,
        WM_KEYDOWN if down(VK_SHIFT) && w == VK_DELETE as usize => WM_CUT,
        EM_PASTESPECIAL => WM_PASTE,
        WM_COPY | WM_CUT | WM_PASTE | EM_CANUNDO | EM_CANREDO | WM_UNDO | EM_UNDO | EM_REDO => msg,
        WM_CHAR
        | WM_UNICHAR
        | WM_CLEAR
        | WM_IME_ENDCOMPOSITION
        | WM_IME_COMPOSITION
        | EM_REPLACESEL
        | WM_SETTEXT
        | WM_KEYDOWN
            if !e.composing =>
        {
            msg
        }
        _ => return DefSubclassProc(h, msg, w, l),
    };
    if e.composing {
        return 0;
    }
    let mut before = selection(h);
    if msg == WM_CHAR && (0xd800..=0xdbff).contains(&w) {
        e.pending_pair = Some(before);
        return DefSubclassProc(h, msg, w, l);
    }
    if msg == WM_CHAR && (0xdc00..=0xdfff).contains(&w) {
        before = e.pending_pair.take().unwrap_or(before);
    }
    let result = match action {
        EM_CANUNDO => return (!e.undo.is_empty()) as isize,
        EM_CANREDO => return (!e.redo.is_empty()) as isize,
        EM_UNDO | WM_UNDO | EM_REDO => return e.undo(h, action == EM_REDO),
        WM_CUT | WM_PASTE | WM_COPY => {
            e.clipboard(h, action);
            0
        }
        _ => DefSubclassProc(h, msg, w, l),
    };
    if !composing(h) {
        e.sync(h, before);
    }
    result
}

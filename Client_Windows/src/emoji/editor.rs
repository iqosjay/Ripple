//! Decorate the native Unicode RichEdit without inserting OLE objects or altering its undo stack.
use super::*;
use crate::emoji::{self, Span};
use windows_sys::Win32::UI::Controls::EM_GETSEL;

const RICH_POS_FROM_CHAR: u32 = WM_USER + 38;

pub(super) fn attach(h: HWND) -> bool {
    unsafe { SetWindowSubclass(h, Some(procedure), 1, 0) != 0 }
}

fn content(h: HWND) -> String {
    unsafe {
        let mut buffer = vec![0u16; GetWindowTextLengthW(h).max(0) as usize + 1];
        let n = GetWindowTextW(h, buffer.as_mut_ptr(), buffer.len() as i32);
        // RichEdit selection and hit-test positions count one unit per paragraph break.
        String::from_utf16_lossy(&buffer[..n.max(0) as usize]).replace("\r\n", "\r")
    }
}

fn selection(h: HWND) -> (u32, u32) {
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

fn replace(h: HWND, range: (u32, u32), value: &str) {
    unsafe {
        SendMessageW(h, EM_SETSEL, range.0 as usize, range.1 as isize);
        SendMessageW(h, EM_REPLACESEL, 1, wide(value).as_ptr() as isize);
        invalidate(h);
    }
}

fn whole(spans: &[Span], (mut start, mut end): (u32, u32)) -> (u32, u32) {
    for span in spans {
        let limit = span.start + span.length;
        if span.start < start && start < limit {
            start = if start == end { limit } else { span.start };
        }
        if span.start < end && end < limit {
            end = limit;
        }
    }
    (start, end)
}

pub(super) fn insert(h: HWND, value: &str) {
    let text = content(h);
    let range = whole(&emoji::spans(&text), selection(h));
    if text.encode_utf16().count() + value.encode_utf16().count()
        <= 4096 + (range.1 - range.0) as usize
    {
        replace(h, range, value);
    }
}

fn delete(h: HWND, back: bool) -> bool {
    let (start, end) = selection(h);
    let spans = emoji::spans(&content(h));
    if start != end {
        let range = whole(&spans, (start, end));
        if range != (start, end) {
            replace(h, range, "");
            return true;
        }
    } else {
        for span in &spans {
            let limit = span.start + span.length;
            let touches = if back {
                span.start < start && start <= limit
            } else {
                span.start <= start && start < limit
            };
            if touches {
                replace(h, (span.start, limit), "");
                return true;
            }
        }
    }
    false
}

unsafe extern "system" fn procedure(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    match msg {
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(procedure), id);
        }
        WM_CHAR | WM_KEYDOWN
            if (msg == WM_CHAR && w == VK_BACK as usize)
                || (msg == WM_KEYDOWN && w == VK_DELETE as usize) =>
        {
            if !composing(h) && !down(VK_CONTROL) && !down(VK_SHIFT) && delete(h, msg == WM_CHAR) {
                return 0;
            }
            return DefSubclassProc(h, msg, w, l);
        }
        WM_PAINT | WM_PRINTCLIENT => {
            let spans = emoji::spans(&content(h));
            if !spans.is_empty() {
                if msg == WM_PRINTCLIENT || w != 0 {
                    if w != 0 {
                        render(h, w as HDC, &spans);
                        return 0;
                    }
                } else if paint(h, &spans) {
                    return 0;
                }
            }
        }
        WM_SETFOCUS
        | WM_KILLFOCUS
        | WM_VSCROLL
        | WM_MOUSEWHEEL
        | EM_SETSEL
        | WM_LBUTTONUP
        | WM_KEYDOWN
        | WM_IME_ENDCOMPOSITION => {
            let result = DefSubclassProc(h, msg, w, l);
            // RichEdit can update the selection or scroll its own pixels without EN_CHANGE.
            invalidate(h);
            return result;
        }
        WM_MOUSEMOVE if w & 1 != 0 => {
            let result = DefSubclassProc(h, msg, w, l);
            invalidate(h);
            return result;
        }
        _ => {}
    }
    DefSubclassProc(h, msg, w, l)
}

// Let RichEdit lay out the original text once. No native emoji pixels reach the window
// between a text repaint and the image pass, even during a partial invalidation.
unsafe fn render(h: HWND, dc: HDC, spans: &[Span]) {
    let saved = SaveDC(dc);
    let mut bounds = RECT::default();
    GetClientRect(h, &mut bounds);
    SetDCBrushColor(dc, COLORS.get().1);
    FillRect(dc, &bounds, GetStockObject(DC_BRUSH));
    DefSubclassProc(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
    if saved != 0 {
        RestoreDC(dc, saved);
    }
    decorate(h, dc, spans);
}

unsafe fn paint(h: HWND, spans: &[Span]) -> bool {
    let mut bounds = RECT::default();
    GetClientRect(h, &mut bounds);
    if bounds.right <= 0 || bounds.bottom <= 0 {
        return false;
    }
    let dc = CreateCompatibleDC(ptr::null_mut());
    if dc.is_null() {
        return false;
    }
    let screen = GetDC(h);
    let bitmap = CreateCompatibleBitmap(screen, bounds.right, bounds.bottom);
    ReleaseDC(h, screen);
    if bitmap.is_null() {
        DeleteDC(dc);
        return false;
    }
    let old = SelectObject(dc, bitmap);
    let mut ps = PAINTSTRUCT::default();
    let output = BeginPaint(h, &mut ps);
    if !output.is_null() {
        render(h, dc, spans);
        BitBlt(output, 0, 0, bounds.right, bounds.bottom, dc, 0, 0, SRCCOPY);
    }
    EndPaint(h, &ps);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    true
}

unsafe fn point(h: HWND, at: u32) -> POINT {
    let mut p = POINT::default();
    SendMessageW(
        h,
        RICH_POS_FROM_CHAR,
        (&mut p as *mut POINT) as usize,
        at as isize,
    );
    p
}

unsafe fn decorate(h: HWND, dc: HDC, spans: &[Span]) {
    let saved = SaveDC(dc);
    if saved == 0 {
        return;
    }
    let mut rect = RECT::default();
    GetClientRect(h, &mut rect);
    let font = SendMessageW(h, WM_GETFONT, 0, 0) as HFONT;
    if !font.is_null() {
        SelectObject(dc, font);
    }
    let mut metrics = TEXTMETRICW::default();
    GetTextMetricsW(dc, &mut metrics);
    let height = metrics.tmHeight.max(1);
    let (start, end) = selection(h);
    SetStretchBltMode(dc, HALFTONE);
    SetBrushOrgEx(dc, 0, 0, ptr::null_mut());
    let mut data = Vec::new();
    let mut previous = None;
    for span in spans {
        let a = point(h, span.start);
        if a.y >= rect.bottom || a.y + height <= 0 {
            continue;
        }
        let b = point(h, span.start + span.length);
        let (left, width) = if a.y == b.y {
            (a.x.min(b.x), (a.x - b.x).abs())
        } else {
            (a.x, height.min(rect.right - a.x))
        };
        if width < 1 || left >= rect.right || left + width <= 0 {
            continue;
        }
        let Some(image) = emoji::picture(span.id) else {
            continue;
        };
        let selected = GetFocus() == h && start < span.start + span.length && end > span.start;
        let bg = if selected {
            GetSysColor(COLOR_HIGHLIGHT)
        } else {
            COLORS.get().1
        };
        let cell = RECT {
            left,
            top: a.y,
            right: left + width,
            bottom: a.y + height,
        };
        SetDCBrushColor(dc, bg);
        FillRect(dc, &cell, GetStockObject(DC_BRUSH));
        let side = width.min(height);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: image.width as i32,
                biHeight: -(image.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // Composite the premultiplied image on the native selection or editor color before scaling.
        if previous != Some((span.id, bg)) {
            previous = Some((span.id, bg));
            data.clear();
            let color = bgr(bg).to_le_bytes();
            for pixel in image.pixels.chunks_exact(4) {
                let left = 255 - pixel[3] as u16;
                for n in 0..3 {
                    data.push(
                        pixel[n].saturating_add(((color[n] as u16 * left + 127) / 255) as u8),
                    );
                }
                data.push(255);
            }
        }
        StretchDIBits(
            dc,
            left + (width - side) / 2,
            a.y + (height - side) / 2,
            side,
            side,
            0,
            0,
            image.width as i32,
            image.height as i32,
            data.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
    RestoreDC(dc, saved);
}

#[test]
fn native_chat_preserves_unicode_and_paints_android_images() {
    unsafe {
        let parent = CreateWindowExW(
            0,
            w!("STATIC"),
            ptr::null(),
            WS_POPUP,
            0,
            0,
            560,
            260,
            ptr::null_mut(),
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        );
        assert!(!parent.is_null());
        let mut input = Inputs::create(parent).unwrap();
        let h = input.hwnd[CHAT];
        for scale in [1., 1.25, 1.5] {
            input.configure(scale, Palette::from_dark(scale > 1.));
            input.show(CHAT, Rect(0., 0., 320., 96.));
            input.apply(scale);
            input.set(CHAT, "A\n你好");
            input.insert("😀");
            input.insert("👩🏽‍💻");
            assert_eq!(input.text(CHAT), "A\n你好😀👩🏽‍💻");
            let value = content(h);
            let spans = emoji::spans(&value);
            assert_eq!(spans[0].start, 4);
            let screen = GetDC(parent);
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 540, 160);
            let old = SelectObject(dc, bmp);
            SendMessageW(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
            // A hidden RichEdit computes its first real line layout during WM_PRINTCLIENT.
            let a = point(h, 4);
            let b = point(h, 6);
            assert!(a.y > 0 && b.x > a.x);
            let mut gold = 0;
            for y in a.y..a.y + 32 {
                for x in a.x..b.x {
                    let rgb = GetPixel(dc, x, y).to_le_bytes();
                    if rgb[0] > 200 && rgb[1] > 100 && rgb[2] < 110 {
                        gold += 1;
                    }
                }
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            ReleaseDC(parent, screen);
            assert!(gold > 35, "missing image at scale {scale}: {gold}");
            assert_eq!(input.text(CHAT), "A\n你好😀👩🏽‍💻");
            SendMessageW(h, WM_CHAR, VK_BACK as usize, 0);
            assert_eq!(input.text(CHAT), "A\n你好😀");
            SendMessageW(h, WM_UNDO, 0, 0);
            assert_eq!(input.text(CHAT), "A\n你好😀👩🏽‍💻");
            SendMessageW(h, EM_SETSEL, 7, 9);
            input.insert("🇨🇳");
            assert_eq!(input.text(CHAT), "A\n你好😀🇨🇳");
            SendMessageW(h, EM_SETSEL, 4, 4);
            SendMessageW(h, WM_KEYDOWN, VK_DELETE as usize, 0);
            assert_eq!(input.text(CHAT), "A\n你好🇨🇳");
            input.set(CHAT, "😀😀😀\n👩🏽‍💻🇨🇳");
            let value = content(h);
            assert_eq!(emoji::spans(&value).len(), 5);
            // Choose a boundary inside the ZWJ sequence, after its first surrogate pair.
            SendMessageW(h, EM_SETSEL, 9, 9);
            assert_eq!(whole(&emoji::spans(&value), (9, 9)), (14, 14));
            // Some Windows versions snap EM_SETSEL to the cluster start before we read it.
            let caret = selection(h).0;
            input.insert("🙂");
            let expected = if caret == 7 {
                "😀😀😀\n🙂👩🏽‍💻🇨🇳"
            } else {
                "😀😀😀\n👩🏽‍💻🙂🇨🇳"
            };
            assert_eq!(input.text(CHAT), expected);
            SendMessageW(h, WM_UNDO, 0, 0);
            assert_eq!(content(h), value);
        }
        DestroyWindow(parent);
    }
}

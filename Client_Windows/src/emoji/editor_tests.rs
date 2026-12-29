use super::*;

use std::sync::atomic::{AtomicU32, Ordering};
static CHANGES: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn track_draft(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    if msg == WM_COMMAND && w & 0xffff == 100 + CHAT && (w >> 16) as u32 == EN_CHANGE {
        CHANGES.fetch_add(1, Ordering::Relaxed);
    }
    DefSubclassProc(h, msg, w, l)
}

const RICH_POS_FROM_CHAR: u32 = WM_USER + 38;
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

#[test]
fn rich_edit_embeds_original_images_and_textizes_only_for_transmission() {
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
        assert_ne!(SetWindowSubclass(parent, Some(track_draft), 1, 0), 0);
        let mut input = Inputs::create(parent).unwrap();
        let h = input.hwnd[CHAT];
        for scale in [1., 1.25, 1.5] {
            input.configure(scale, Palette::from_dark(scale > 1.));
            input.show(CHAT, Rect(0., 0., 320., 96.));
            input.apply(scale);
            input.set(CHAT, "A\n你好");
            CHANGES.store(0, Ordering::Relaxed);
            input.insert("😀");
            input.insert("👩🏽‍💻");
            assert!(
                CHANGES.load(Ordering::Relaxed) >= 2,
                "missing draft change notifications"
            );
            assert_eq!(input.text(CHAT), "A\n你好😀👩🏽‍💻");

            let doc = Document::open(h).unwrap();
            assert_eq!(doc.raw().unwrap(), "A\r你好\u{fffc}\u{fffc}");
            assert_eq!(doc.selected((3, 6)).unwrap(), "好😀👩🏽‍💻");
            assert_eq!(selection(h), (6, 6));
            let screen = GetDC(parent);
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 540, 160);
            let old = SelectObject(dc, bmp);
            SendMessageW(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
            // A hidden RichEdit computes its first real line layout during WM_PRINTCLIENT.
            let a = point(h, 4);
            let b = point(h, 5);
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
            SendMessageW(h, WM_KEYDOWN, VK_BACK as usize, 0);
            SendMessageW(h, WM_CHAR, VK_BACK as usize, 0);
            assert_eq!(input.text(CHAT), "A\n你好😀");
            SendMessageW(h, WM_UNDO, 0, 0);
            assert_eq!(input.text(CHAT), "A\n你好😀👩🏽‍💻");
            select(h, (5, 6));
            input.insert("🇨🇳");
            assert_eq!(input.text(CHAT), "A\n你好😀🇨🇳");
            select(h, (4, 4));
            SendMessageW(h, WM_KEYDOWN, VK_DELETE as usize, 0);
            assert_eq!(input.text(CHAT), "A\n你好🇨🇳");
            SendMessageW(h, WM_UNDO, 0, 0);
            assert_eq!(input.text(CHAT), "A\n你好😀🇨🇳");
            SendMessageW(h, EM_REDO, 0, 0);
            assert_eq!(input.text(CHAT), "A\n你好🇨🇳");
            input.set(CHAT, "❤❤️🫱🏻‍🫲🏿1️⃣\n");
            assert_eq!(doc.raw().unwrap(), "\u{fffc}".repeat(4) + "\r");
            assert_eq!(input.text(CHAT), "❤❤️🫱🏻‍🫲🏿1️⃣\n");
            assert_eq!(SendMessageW(h, WM_UNDO, 0, 0), 0);
            select(h, (1, 3));
            input.insert("👨‍👩‍👧‍👦");
            assert_eq!(input.text(CHAT), "❤👨‍👩‍👧‍👦1️⃣\n");
            SendMessageW(h, WM_UNDO, 0, 0);
            assert_eq!(input.text(CHAT), "❤❤️🫱🏻‍🫲🏿1️⃣\n");
            assert_eq!(selection(h), (1, 3));
            input.set(CHAT, "");
            for unit in "👩🏽‍💻".encode_utf16() {
                SendMessageW(h, WM_CHAR, unit as usize, 0);
            }
            assert_eq!(input.text(CHAT), "👩🏽‍💻");
            assert_eq!(doc.raw().unwrap(), "\u{fffc}");
            input.set(CHAT, "字👩🏼‍💻字");
            select(h, (1, 2));
            input.insert("👩🏼‍💻");
            assert_eq!(input.text(CHAT), "字👩🏼‍💻字");
            assert_eq!(doc.raw().unwrap(), "字\u{fffc}字");
            input.set(CHAT, "{\\rtf1 hello}\n第三行");
            assert_eq!(input.text(CHAT), "{\\rtf1 hello}\n第三行");
            input.set(CHAT, &"A".repeat(4094));
            input.insert("🙂");
            input.insert("X");
            assert_eq!(input.text(CHAT), "A".repeat(4094) + "🙂");
        }
        DestroyWindow(parent);
        assert!(editor(h).is_none());
    }
}

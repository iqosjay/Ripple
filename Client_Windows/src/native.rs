//! Native controls keep IME, copy, selection, undo and password handling in Windows.
use crate::canvas::{bgr, Palette, Rect};
#[path = "emoji/editor.rs"]
mod editor;
use std::{
    cell::Cell,
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr,
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{DataExchange::*, LibraryLoader::*, Memory::*, Registry::*},
        UI::{
            Controls::{Dialogs::*, EM_REPLACESEL, EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETSEL},
            Input::{Ime::*, KeyboardAndMouse::*},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
pub const TRAY: u32 = WM_APP + 1;
pub const EDIT: u32 = WM_APP + 2;
pub const START: u32 = WM_APP + 3;
pub const MAIL: usize = 0;
pub const PASS: usize = 1;
pub const CONFIRM: usize = 2;
pub const CODE: usize = 3;
pub const SEARCH: usize = 4;
pub const CHAT: usize = 5;
pub const FIRST: usize = 6;
pub const SECOND: usize = 7;
pub const GENDER: usize = 8;
const N: usize = GENDER + 1;
const EM_SETBKGNDCOLOR: u32 = WM_USER + 67;
const EM_SETCHARFORMAT: u32 = WM_USER + 68;
const EM_SETEVENTMASK: u32 = WM_USER + 69;
#[repr(C)]
#[derive(Default)]
struct CharFormat {
    size: u32,
    mask: u32,
    effects: u32,
    height: i32,
    offset: i32,
    color: u32,
    charset: u8,
    pitch: u8,
    face: [u16; 32],
}

thread_local! {
    // Win32's TLS macro expands to a lazy fallback even with a const initializer.
    #[allow(clippy::missing_const_for_thread_local)]
    static COLORS: Cell<(u32, u32)> = const { Cell::new((0, 0xffffff)) };
}
pub fn edit_color(dc: HDC) -> isize {
    let (fg, bg) = COLORS.get();
    unsafe {
        SetTextColor(dc, fg);
        SetBkColor(dc, bg);
        SetDCBrushColor(dc, bg);
        GetStockObject(DC_BRUSH) as isize
    }
}
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub fn invalidate(h: HWND) {
    unsafe {
        InvalidateRect(h, ptr::null(), 0);
    }
}
pub fn dark_system() -> bool {
    let mut value = 1u32;
    let mut size = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        );
    }
    value == 0
}
pub fn dark_titlebar(h: HWND, dark: bool) {
    let value = dark as u32;
    unsafe {
        DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&value as *const u32).cast(),
            4,
        );
        let mica = 2u32;
        DwmSetWindowAttribute(
            h,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&mica as *const u32).cast(),
            4,
        );
    }
}
pub fn front(h: HWND) {
    unsafe {
        ShowWindow(
            h,
            if IsIconic(h) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(h);
    }
}
pub fn ask(h: HWND, question: &str) -> bool {
    unsafe {
        MessageBoxW(
            h,
            wide(question).as_ptr(),
            w!("涟音 Ripple"),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub fn menu(h: HWND, items: &[(i32, &str)]) -> i32 {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        for &(id, name) in items {
            AppendMenuW(
                menu,
                if id == 0 { MF_SEPARATOR } else { MF_STRING },
                id as usize,
                wide(name).as_ptr(),
            );
        }
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            p.x,
            p.y,
            0,
            h,
            ptr::null(),
        );
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        id
    }
}
fn fill(out: &mut [u16], s: &str) {
    for (i, c) in s.encode_utf16().take(out.len() - 1).enumerate() {
        out[i] = c
    }
}
pub fn tray(h: HWND, op: u32, notice: Option<(&str, &str)>) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            uCallbackMessage: TRAY,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            hIcon: icon(),
            ..Default::default()
        };
        fill(&mut data.szTip, "涟音 Ripple");
        if let Some((title, text)) = notice {
            data.uFlags |= NIF_INFO;
            data.dwInfoFlags = NIIF_USER | NIIF_RESPECT_QUIET_TIME;
            fill(&mut data.szInfoTitle, title);
            fill(&mut data.szInfo, text);
        }
        Shell_NotifyIconW(op, &data) != 0
    }
}
pub fn icon() -> HICON {
    unsafe { LoadIconW(GetModuleHandleW(ptr::null()), 1usize as _) }
}
pub fn file_dialog(h: HWND, avatar: bool, save: Option<&str>) -> Option<PathBuf> {
    let filter = wide(if let Some(ext) = save {
        format!("附件\0*.{ext}\0")
    } else if avatar {
        "头像图片\0*.jpg;*.jpeg;*.png;*.webp;*.bmp\0".into()
    } else {
        "图片、语音与视频\0*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.mp3;*.wav;*.ogg;*.opus;*.flac;*.m4a;*.mp4\0".into()
    });
    let mut name = vec![0u16; 32768];
    let ext = wide(save.unwrap_or(""));
    if let Some(ext) = save {
        fill(
            &mut name,
            &format!(
                "Ripple-{}.{ext}",
                time::OffsetDateTime::now_utc().unix_timestamp()
            ),
        )
    }
    let mut d = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        nFilterIndex: 1,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        Flags: OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_PATHMUSTEXIST
            | OFN_EXPLORER
            | if save.is_some() {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let ok = unsafe {
        if save.is_some() {
            GetSaveFileNameW(&mut d)
        } else {
            GetOpenFileNameW(&mut d)
        }
    };
    if ok == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(
        &name[..name.iter().position(|&b| b == 0)?],
    )))
}
pub fn dropped(h: HDROP) -> Option<PathBuf> {
    unsafe {
        let mut b = vec![0u16; 32768];
        let n = DragQueryFileW(h, 0, b.as_mut_ptr(), b.len() as u32) as usize;
        DragFinish(h);
        (n > 0 && n < b.len()).then(|| PathBuf::from(OsString::from_wide(&b[..n])))
    }
}
pub fn copy(h: HWND, s: &str) {
    copy_text(h, s);
}
fn copy_text(h: HWND, s: &str) -> bool {
    let text = wide(s);
    unsafe {
        if OpenClipboard(h) == 0 {
            return false;
        }
        let mut copied = false;
        let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
        let p = GlobalLock(memory);
        if !p.is_null() {
            ptr::copy_nonoverlapping(text.as_ptr(), p.cast(), text.len());
            GlobalUnlock(memory);
            if EmptyClipboard() == 0 || SetClipboardData(13, memory).is_null() {
                GlobalFree(memory);
            } else {
                copied = true;
            }
        } else if !memory.is_null() {
            GlobalFree(memory);
        }
        CloseClipboard();
        copied
    }
}
pub fn paste_photo(h: HWND) -> Option<Vec<u8>> {
    unsafe {
        if IsClipboardFormatAvailable(13) != 0
            || IsClipboardFormatAvailable(8) == 0
            || OpenClipboard(h) == 0
        {
            return None;
        }
        let data = GetClipboardData(8);
        let n = GlobalSize(data);
        let result = if (40..=16 * 1024 * 1024).contains(&n) {
            let p = GlobalLock(data);
            if !p.is_null() {
                let dib = std::slice::from_raw_parts(p.cast::<u8>(), n);
                let head = u32::from_le_bytes(dib[0..4].try_into().unwrap());
                let bits = u16::from_le_bytes(dib[14..16].try_into().unwrap());
                let compression = u32::from_le_bytes(dib[16..20].try_into().unwrap());
                let mut buf = vec![];
                if (40..=124).contains(&head)
                    && matches!(bits, 24 | 32)
                    && matches!(compression, 0 | 3)
                {
                    let offset = 14
                        + head
                        + if head == 40 && compression == 3 {
                            12
                        } else {
                            0
                        };
                    buf.extend(b"BM");
                    buf.extend(((n + 14) as u32).to_le_bytes());
                    buf.extend([0; 4]);
                    buf.extend(offset.to_le_bytes());
                    buf.extend(dib);
                }
                GlobalUnlock(data);
                (!buf.is_empty()).then_some(buf)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}
pub fn composing(h: HWND) -> bool {
    unsafe {
        let ctx = ImmGetContext(h);
        if ctx.is_null() {
            return false;
        }
        let active = ImmGetCompositionStringW(ctx, GCS_COMPSTR, ptr::null_mut(), 0) > 0;
        ImmReleaseContext(h, ctx);
        active
    }
}
pub fn down(key: u16) -> bool {
    unsafe { GetKeyState(key as i32) < 0 }
}

pub struct Inputs {
    hwnd: [HWND; N],
    font: HFONT,
    places: [Option<Rect>; N],
    want: [Option<Rect>; N],
    next: Option<usize>,
}
impl Inputs {
    #[cfg(test)]
    pub fn detached() -> Self {
        Self {
            hwnd: [ptr::null_mut(); N],
            font: ptr::null_mut(),
            places: [None; N],
            want: [None; N],
            next: None,
        }
    }
    #[cfg(test)]
    pub fn layout(&self) -> &[Option<Rect>] {
        &self.want
    }

    pub fn create(parent: HWND) -> Option<Self> {
        unsafe {
            if LoadLibraryExW(
                w!("Msftedit.dll"),
                ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .is_null()
            {
                return None;
            }
            let mut hwnd = [ptr::null_mut(); N];
            for (i, control) in hwnd.iter_mut().enumerate() {
                let class = if i == CHAT {
                    w!("RICHEDIT50W")
                } else {
                    w!("EDIT")
                };
                let style = match i {
                    PASS | CONFIRM => ES_PASSWORD | ES_AUTOHSCROLL,
                    CODE => ES_NUMBER | ES_AUTOHSCROLL,
                    CHAT => ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | editor::NO_OLE_DROP,
                    _ => ES_AUTOHSCROLL,
                };
                *control = CreateWindowExW(
                    0,
                    class,
                    ptr::null(),
                    WS_CHILD | WS_TABSTOP | style as u32,
                    0,
                    0,
                    0,
                    0,
                    parent,
                    (100 + i) as _,
                    GetModuleHandleW(ptr::null()),
                    ptr::null(),
                );
                if control.is_null() {
                    return None;
                }
                SendMessageW(
                    *control,
                    EM_SETLIMITTEXT,
                    match i {
                        MAIL => 254,
                        // The server counts Unicode scalars. A scalar may use two UTF-16 units.
                        PASS | CONFIRM => 256,
                        CODE => 6,
                        CHAT => 4096,
                        SECOND => 280,
                        _ => 256,
                    },
                    0,
                );
                if i == CHAT {
                    SendMessageW(*control, EM_SETEVENTMASK, 0, 1);
                    if !editor::attach(*control) {
                        return None;
                    }
                }
            }
            let inputs = Self {
                hwnd,
                font: ptr::null_mut(),
                places: [None; N],
                want: [None; N],
                next: None,
            };
            inputs.cue(MAIL, "name@example.com");
            inputs.cue(PASS, "输入密码");
            inputs.cue(CONFIRM, "再次输入新密码");
            inputs.cue(CODE, "6 位验证码");
            inputs.cue(SEARCH, "搜索");
            Some(inputs)
        }
    }
    pub fn configure(&mut self, scale: f32, p: Palette) {
        unsafe {
            let font = CreateFontW(
                -(15. * scale).round() as i32,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET as _,
                0,
                0,
                CLEARTYPE_QUALITY as _,
                0,
                w!("Segoe UI"),
            );
            for h in self.hwnd {
                SendMessageW(h, WM_SETFONT, font as usize, 1);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            self.font = font;
            COLORS.set((bgr(p.text), bgr(p.pane)));
            let fmt = CharFormat {
                size: size_of::<CharFormat>() as u32,
                mask: 0x40000000,
                color: bgr(p.text),
                ..Default::default()
            };
            SendMessageW(self.hwnd[CHAT], EM_SETBKGNDCOLOR, 0, bgr(p.pane) as isize);
            SendMessageW(
                self.hwnd[CHAT],
                EM_SETCHARFORMAT,
                4,
                (&fmt as *const CharFormat) as isize,
            );
            for h in self.hwnd {
                invalidate(h);
            }
            self.places.fill(None);
        }
    }
    pub fn cue(&self, i: usize, s: &str) {
        unsafe {
            SendMessageW(self.hwnd[i], EM_SETCUEBANNER, 1, wide(s).as_ptr() as isize);
        }
    }
    pub fn set(&self, i: usize, s: &str) {
        if i == CHAT {
            editor::set(self.hwnd[i], s);
            return;
        }
        unsafe {
            let v = s.replace('\n', "\r\n");
            SetWindowTextW(self.hwnd[i], wide(v).as_ptr());
            SendMessageW(self.hwnd[i], EM_SETSEL, usize::MAX, -1);
        }
    }
    pub fn insert(&self, s: &str) {
        editor::insert(self.hwnd[CHAT], s);
    }
    fn units(&self, i: usize) -> Vec<u16> {
        #[cfg(test)]
        if self.hwnd[i].is_null() {
            return Vec::new();
        }
        unsafe {
            let h = self.hwnd[i];
            let mut b = vec![0u16; (GetWindowTextLengthW(h) + 1).max(2) as usize];
            let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
            b.truncate(n.max(0) as usize);
            b
        }
    }
    pub fn profile_text(&self, i: usize) -> Option<String> {
        String::from_utf16(&self.units(i)).ok()
    }
    pub fn text(&self, i: usize) -> String {
        if i == CHAT {
            return editor::content(self.hwnd[i]);
        }
        let mut b = self.units(i);
        let s = String::from_utf16_lossy(&b);
        if matches!(i, PASS | CONFIRM | CODE) {
            zeroize::Zeroize::zeroize(&mut b)
        }
        s
    }
    pub fn show(&mut self, i: usize, r: Rect) {
        self.want[i] = Some(r)
    }
    pub fn focus(&mut self, i: usize) {
        self.next = Some(i)
    }
    pub fn focused(&self) -> Option<usize> {
        #[cfg(test)]
        if self.hwnd[0].is_null() {
            return None;
        }
        let focus = unsafe { GetFocus() };
        self.hwnd.iter().position(|&h| h == focus)
    }
    pub fn tab(&mut self, back: bool) {
        let at = self.focused().unwrap_or(N - 1);
        if let Some(i) = (1..=N)
            .map(|n| (at + if back { N - n } else { n }) % N)
            .find(|&i| self.places[i].is_some())
        {
            self.focus(i)
        }
    }
    pub fn apply(&mut self, scale: f32) {
        unsafe {
            for (i, h) in self.hwnd.iter().copied().enumerate() {
                if self.want[i] == self.places[i] && self.want[i].is_some() {
                    continue;
                }
                if let Some(Rect(x, y, w, hgt)) = self.want[i] {
                    let px = |v: f32| (v * scale).round() as i32;
                    SetWindowPos(
                        h,
                        ptr::null_mut(),
                        px(x),
                        px(y),
                        px(w),
                        px(hgt),
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
                    );
                } else if IsWindowVisible(h) != 0
                    || GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0
                {
                    ShowWindow(h, SW_HIDE);
                }
            }
            self.places = self.want;
            self.want.fill(None);
            if let Some(i) = self.next.take().filter(|&i| self.places[i].is_some()) {
                SetFocus(self.hwnd[i]);
            }
        }
    }
}
impl Drop for Inputs {
    fn drop(&mut self) {
        unsafe {
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}

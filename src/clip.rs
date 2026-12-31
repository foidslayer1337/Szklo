//! Clipboard formats for files and text.
use super::*;
use windows_sys::Win32::System::{DataExchange::*, Memory::*};
unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
    if h.is_null() {
        return false;
    }
    let ptr = GlobalLock(h);
    if !ptr.is_null() {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
        GlobalUnlock(h);
        if !SetClipboardData(format, h).is_null() {
            return true;
        }
    }
    GlobalFree(h);
    false
}
unsafe fn effect() -> u32 {
    RegisterClipboardFormatW(wide("Preferred DropEffect").as_ptr())
}
pub unsafe fn copy(hwnd: HWND, paths: &[PathBuf], cut: bool, text: bool) -> bool {
    if OpenClipboard(hwnd) == 0 {
        return false;
    }
    EmptyClipboard();
    let mut v = if text {
        vec![]
    } else {
        vec![20u16, 0, 0, 0, 0, 0, 0, 0, 1, 0]
    };
    for p in paths {
        v.extend(p.as_os_str().encode_wide());
        if text {
            v.extend([13, 10])
        } else {
            v.push(0)
        }
    }
    if text && v.len() > 1 {
        v.truncate(v.len() - 2)
    }
    v.push(0);
    let ok = put(
        if text { 13 } else { 15 },
        std::slice::from_raw_parts(v.as_ptr().cast(), v.len() * 2),
    );
    if !text && ok {
        put(effect(), &[if cut { 2 } else { 1 }, 0, 0, 0]);
    }
    CloseClipboard();
    ok
}
pub unsafe fn put_text(hwnd: HWND, s: &str) -> bool {
    copy(hwnd, &[PathBuf::from(s)], false, true)
}
pub unsafe fn string(hwnd: HWND) -> String {
    if OpenClipboard(hwnd) == 0 {
        return String::new();
    }
    let h = GetClipboardData(13);
    let mut s = String::new();
    if !h.is_null() {
        let p = GlobalLock(h);
        if !p.is_null() {
            let u = std::slice::from_raw_parts(p.cast::<u16>(), GlobalSize(h) / 2);
            s = String::from_utf16_lossy(&u[..u.iter().position(|&x| x == 0).unwrap_or(u.len())]);
            GlobalUnlock(h);
        }
    }
    CloseClipboard();
    s
}
pub unsafe fn empty(hwnd: HWND) {
    if OpenClipboard(hwnd) != 0 {
        EmptyClipboard();
        CloseClipboard();
    }
}
/// Cheap enough to ask before showing a menu.
pub fn has_files() -> bool {
    unsafe { IsClipboardFormatAvailable(15) != 0 }
}
pub unsafe fn read(hwnd: HWND) -> (Vec<PathBuf>, bool) {
    let mut v = vec![];
    let mut cut = false;
    if OpenClipboard(hwnd) != 0 {
        let h = GetClipboardData(15);
        if !h.is_null() {
            for n in 0..DragQueryFileW(h, u32::MAX, null_mut(), 0) {
                let len = DragQueryFileW(h, n, null_mut(), 0);
                let mut buf = vec![0; len as usize + 1];
                if DragQueryFileW(h, n, buf.as_mut_ptr(), len + 1) > 0 {
                    v.push(std::ffi::OsString::from_wide(&buf[..len as usize]).into())
                }
            }
            let e = GetClipboardData(effect());
            if !e.is_null() && GlobalSize(e) >= 4 {
                let p = GlobalLock(e);
                if !p.is_null() {
                    cut = *p.cast::<u32>() == 2;
                    GlobalUnlock(e);
                }
            }
        }
        CloseClipboard();
    }
    (v, cut)
}

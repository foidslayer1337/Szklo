use super::*;
pub fn kind(ext: &str, folder: bool, drive: bool) -> usize {
    if drive {
        return 1;
    }
    if folder {
        return 0;
    }
    match ext {
        "jpg" | "jpeg" | "jxl" | "png" | "gif" | "webp" | "bmp" | "avif" | "heic" | "svg"
        | "ico" | "tif" | "tiff" | "psd" | "raw" => 2,
        "mp3" | "aac" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "wma" | "aiff" | "mid" => 3,
        "mp4" | "avi" | "mpeg" | "mov" | "mkv" | "webm" | "wmv" | "m4v" | "flv" => 4,
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" => 5,
        "exe" | "msi" | "msix" | "appx" | "com" | "scr" => 6,
        "txt" | "md" | "rtf" | "log" | "nfo" | "srt" => 7,
        "pdf" => 8,
        "doc" | "docx" | "docm" | "odt" => 9,
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" => 10,
        "ppt" | "pptx" | "odp" => 11,
        "c" | "cpp" | "h" | "cs" | "java" | "js" | "ts" | "go" | "py" | "ps1" | "bat" | "cmd"
        | "sh" | "lua" | "php" | "rb" | "swift" | "kt" => 12,
        "rs" | "html" | "htm" => 13,
        "css" | "scss" | "json" | "xml" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "vue"
        | "tsx" | "jsx" => 14,
        "lnk" | "url" => 15,
        "db" | "sqlite" | "sqlite3" | "sql" | "mdb" => 16,
        "otf" | "ttf" | "woff" | "woff2" => 17,
        _ => 18,
    }
}
pub struct Atlas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    side: i32,
}
impl Atlas {
    pub unsafe fn new(target: HDC, size: i32) -> Option<Self> {
        let (side, data): (i32, &[u8]) = match size {
            ..=23 => (23, include_bytes!(concat!(env!("OUT_DIR"), "/icons23.bin"))),
            24..=34 => (34, include_bytes!(concat!(env!("OUT_DIR"), "/icons34.bin"))),
            _ => (46, include_bytes!(concat!(env!("OUT_DIR"), "/icons46.bin"))),
        };
        let mut info: BITMAPINFO = zeroed();
        let head = &mut info.bmiHeader;
        head.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        head.biWidth = side;
        head.biHeight = -19 * side;
        head.biPlanes = 1;
        head.biBitCount = 32;
        assert_eq!(data.len(), (side * side * 19 * 4) as usize);
        let mut ptr = null_mut();
        let bitmap = CreateDIBSection(target, &info, 0, &mut ptr, null_mut(), 0);
        if bitmap.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast(), data.len());
        let dc = CreateCompatibleDC(target);
        if dc.is_null() {
            DeleteObject(bitmap);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        Some(Self {
            dc,
            bitmap,
            old,
            side,
        })
    }
    pub unsafe fn draw(&self, target: HDC, id: usize, x: i32, y: i32, size: i32) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        GdiAlphaBlend(
            target,
            x,
            y,
            size,
            size,
            self.dc,
            0,
            self.side * id as i32,
            self.side,
            self.side,
            blend,
        ) != 0
    }
}
impl Drop for Atlas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

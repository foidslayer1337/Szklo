use super::*;
pub const WHITE: u32 = 0xf5f5f5;
pub const DIM: u32 = 0xbababa;
pub const LINE: u32 = 0x383838;
pub const MID: u32 = 0x303030;
pub const SEL: u32 = 0x424242;
pub const DROP_FILL: u32 = 0x615449;
pub type Box4 = [i32; 4];
pub fn inside([x, y, w, h]: Box4, (a, b): (i32, i32)) -> bool {
    a >= x && a < x + w && b >= y && b < y + h
}
pub struct Canvas {
    atlas: Option<builtin::Atlas>,
    dc: HDC,
    previous: usize,
    changed: Vec<(i32, i32)>,
    track: i32,
    old_mouse: (i32, i32),
    pub list: bool,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
    s: f32,
    fonts: [HFONT; 6],
    pub style: Style,
    pub hits: Vec<(Box4, Act)>,
    pub mouse: (i32, i32),
}
impl Canvas {
    pub unsafe fn new(target: HDC, w: i32, h: i32, s: f32, mouse: (i32, i32)) -> Option<Self> {
        let dc = CreateCompatibleDC(target);
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = 40;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        SetBkMode(dc, TRANSPARENT as _);
        let fonts = [
            (14, 400, "Segoe UI"),
            (13, 400, "Segoe UI"),
            (15, 600, "Segoe UI"),
            (19, 400, "Segoe Fluent Icons"),
            (21, 600, "Segoe UI"),
            (12, 400, "Segoe Fluent Icons"),
        ]
        .map(|(size, weight, name)| {
            CreateFontW(
                -((size as f32 * s).round() as i32),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                wide(name).as_ptr(),
            )
        });
        Some(Self {
            atlas: None,
            dc,
            bitmap,
            previous: 0,
            changed: vec![],
            track: 0,
            old_mouse: mouse,
            list: false,
            old,
            bits: bits.cast(),
            w,
            h,
            s,
            fonts,
            style: Style::default(),
            hits: vec![],
            mouse,
        })
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.s).round() as i32
    }
    pub fn rect(&self, [x, y, w, h]: Box4, col: u32, r: i32) {
        unsafe {
            let b = CreateSolidBrush(col);
            let old = SelectObject(self.dc, b);
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            RoundRect(
                self.dc,
                self.px(x),
                self.px(y),
                self.px(x + w) + 1,
                self.px(y + h) + 1,
                self.px(2 * r),
                self.px(2 * r),
            );
            SelectObject(self.dc, old);
            SelectObject(self.dc, pen);
            DeleteObject(b);
        }
    }
    pub fn txt(&self, [x, y, w, h]: Box4, t: &str, font: usize, col: u32, align: u32) {
        unsafe {
            if w <= 0 {
                return;
            }
            let mut rc = RECT {
                left: self.px(x),
                top: self.px(y),
                right: self.px(x + w),
                bottom: self.px(y + h),
            };
            let old = SelectObject(self.dc, self.fonts[font]);
            SetTextColor(self.dc, col);
            DrawTextW(
                self.dc,
                wide(t).as_ptr(),
                -1,
                &mut rc,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
            SelectObject(self.dc, old);
        }
    }
    pub fn glass(&self, [x, y, w, h]: Box4, r: i32) {
        let round = if self.style.mode == 0 { r } else { 8 };
        self.rect([x, y, w, h], 0x101010, round);
    }
    pub fn embedded(&mut self, kind: usize, x: i32, y: i32, size: i32) -> bool {
        unsafe {
            let side = self.px(size);
            if self.atlas.is_none() {
                self.atlas = builtin::Atlas::new(self.dc, side)
            }
            self.atlas
                .as_ref()
                .is_some_and(|a| a.draw(self.dc, kind, self.px(x), self.px(y), side))
        }
    }
    pub fn icon(&self, icon: HICON, x: i32, y: i32, size: i32) -> bool {
        unsafe {
            DrawIconEx(
                self.dc,
                self.px(x),
                self.px(y),
                icon,
                self.px(size),
                self.px(size),
                0,
                null_mut(),
                DI_NORMAL,
            ) != 0
        }
    }
    pub unsafe fn layer(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        GdiFlush();
        for p in std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize) {
            *p = if *p & 0xffffff == 0 {
                0
            } else {
                *p | 0xff000000
            };
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 248,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x, y },
            &SIZE {
                cx: self.w,
                cy: self.h,
            },
            self.dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
    pub fn button(&mut self, b: Box4, icon: &str, name: &str, a: Act, on: bool) {
        let [x, y, w, h] = b;
        if inside(b, self.mouse) || on {
            self.rect(b, if on { SEL } else { MID }, 10);
            if on && x == 15 {
                self.rect([x + 3, y + h / 2 - 6, 3, 12], DIM, 2)
            }
        }
        self.hits.push((b, a));
        if name.is_empty() {
            self.txt(b, icon, 3, WHITE, 1)
        } else {
            self.txt([x, y, 40, h], icon, 3, WHITE, 1);
            self.txt([x + 42, y, w - 48, h], name, 0, WHITE, 0)
        }
    }
    pub fn fits(&self, w: i32, h: i32, s: f32) -> bool {
        (self.w, self.h, self.s) == (w, h, s)
    }
    pub unsafe fn begin(&mut self, partial: bool, mouse: (i32, i32)) {
        self.changed.clear();
        self.old_mouse = self.mouse;
        self.list = partial;
        self.mouse = mouse;
        self.hits.clear();
        let (x, y, w, h) = self.region(partial);
        IntersectClipRect(self.dc, x, y, x + w, y + h);
        if !partial {
            PatBlt(self.dc, x, y, w, h, BLACKNESS);
        }
    }
    // Move existing rows within the DIB, preserving premultiplied alpha.
    pub fn shift(&mut self, scroll: usize, page: usize, width: i32) -> i32 {
        let offset = |n: usize| (n as f64 * 37. * self.s as f64).round();
        let delta = (offset(scroll) - offset(self.previous)) as i32;
        let diff = scroll as i64 - self.previous as i64;
        self.previous = scroll;
        if !self.list {
            return page as i32;
        }
        let dx = self.px(218);
        let right = self.px(width - 13);
        self.track = right;
        let start = self.px(195);
        let end = self.px(195 + 37 * page as i32);

        unsafe {
            let (_, y, _, h) = self.region(true);
            PatBlt(self.dc, right, y, self.w - right, h, BLACKNESS);
            if diff.unsigned_abs() >= page as u64 {
                return page as i32;
            }
            if delta != 0 {
                GdiFlush();
                let src = start + delta.max(0);
                let count = end - start - delta.abs();
                for n in 0..count {
                    let row = if delta > 0 {
                        src + n
                    } else {
                        src + count - 1 - n
                    };
                    let offset = |y: i32| y as usize * self.w as usize + dx as usize;
                    std::ptr::copy_nonoverlapping(
                        self.bits.add(offset(row)),
                        self.bits.add(offset(row - delta)),
                        (right - dx) as usize,
                    );
                }
            }
        }
        diff as i32
    }
    pub fn reuse(&mut self, k: i32, diff: i32, page: usize, b: Box4) -> bool {
        if !self.list {
            return false;
        }
        let old = k + diff;
        let [x, y, w, h] = b;
        if old >= 0
            && old < page as i32
            && !inside(b, self.mouse)
            && !inside([x, y + diff * 37, w, h], self.old_mouse)
        {
            return true;
        }
        self.changed.push((self.px(y), self.px(y + 37)));
        unsafe {
            PatBlt(
                self.dc,
                self.px(218),
                self.px(y),
                self.px(x + w + 2) - self.px(218),
                self.px(y + 37) - self.px(y),
                BLACKNESS,
            );
        }
        false
    }
    fn region(&self, partial: bool) -> (i32, i32, i32, i32) {
        if !partial {
            return (0, 0, self.w, self.h);
        }
        let x = self.px(218);
        let y = self.px(193);
        (x, y, self.w - x, self.h - y - self.px(35))
    }
    pub unsafe fn update(&self, blur: bool, partial: bool) {
        SelectClipRgn(self.dc, null_mut());
        GdiFlush();
        let (x, y, w, h) = self.region(partial);
        let bg = if blur {
            ((self.style.shade as u32 * 245 / 100 + 10) << 24) | 0x030303
        } else {
            0xff000000 | ((36 - self.style.shade as u32 * 30 / 100) * 0x10101)
        };
        if partial {
            for &(lo, hi) in &self.changed {
                self.alpha(x, lo, self.track - x, hi - lo, bg)
            }
            self.alpha(self.track, y, self.w - self.track, h, bg)
        } else {
            self.alpha(x, y, w, h, bg)
        }
    }
    unsafe fn alpha(&self, x: i32, y: i32, w: i32, h: i32, bg: u32) {
        debug_assert!(x >= 0 && y >= 0 && x + w <= self.w && y + h <= self.h && w >= 0);
        for row in y..y + h {
            let shine = self.style.shine as u32;
            let glint = if self.style.mode == 0 {
                (self.h - row) as u32 * shine / self.h as u32
            } else {
                0
            };
            let tint = |value: u32| {
                let val = (bg & 255) + value;
                (((bg >> 24) + value).min(255) << 24) | (val * 0x10101)
            };
            let panel = tint(5 + shine / 13 + glint / 8);

            let ptr = self.bits.add(row as usize * self.w as usize + x as usize);
            let pixels = std::slice::from_raw_parts_mut(ptr, w as usize);
            if self.list {
                for p in pixels {
                    *p = if *p & 0xffffff == 0 {
                        bg
                    } else {
                        *p | 0xff000000
                    }
                }
                continue;
            }
            for p in pixels {
                *p = match *p & 0xffffff {
                    0 => bg,
                    0x101010 => panel,

                    _ => *p | 0xff000000,
                };
            }
        }
    }

    pub unsafe fn pixels(&self) -> &[u8] {
        std::slice::from_raw_parts(self.bits.cast(), (self.w * self.h * 4) as usize)
    }
    pub unsafe fn show(&self, target: HDC, partial: bool) {
        let (x, y, w, h) = self.region(partial);
        BitBlt(target, x, y, w, h, self.dc, x, y, SRCCOPY);
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
            for f in self.fonts {
                DeleteObject(f);
            }
        }
    }
}
pub fn glyph(i: &Item) -> &'static str {
    if i.dir {
        return if i.path.parent().is_none() {
            "\u{eda2}"
        } else {
            "\u{e8b7}"
        };
    }
    match i.ext.as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "svg" | "heic" => "\u{eb9f}",
        "zip" | "7z" | "rar" | "tar" | "gz" => "\u{f012}",
        "mp4" | "avi" | "mov" | "mkv" | "webm" => "\u{e714}",
        "mp3" | "aac" | "flac" | "wav" | "ogg" => "\u{e8d6}",
        "pdf" => "\u{ea90}",
        "exe" | "msi" => "\u{e71d}",
        "rs" | "py" | "js" | "html" | "cpp" | "css" | "json" => "\u{e943}",
        "txt" | "md" | "docx" | "doc" | "rtf" => "\u{e8a5}",
        "lnk" => "\u{e71b}",
        "xlsx" | "csv" => "\u{e80a}",
        _ => "\u{e7c3}",
    }
}

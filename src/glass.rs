use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub mode: u8,
    pub icons: u8,
    pub shade: u8,
    pub shine: u8,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            mode: 0,
            icons: 0,
            shade: 32,
            shine: 52,
        }
    }
}
impl Style {
    pub fn parse(line: &str) -> Self {
        let mut v = line.split('|').skip(1).map(|p| p.parse::<u8>().ok());
        let d = Self::default();
        Self {
            mode: v.next().flatten().filter(|n| *n < 4).unwrap_or(d.mode),
            shade: v.next().flatten().unwrap_or(d.shade).min(100),
            shine: v.next().flatten().unwrap_or(d.shine).min(100),
            icons: v.next().flatten().filter(|v| *v <= 2).unwrap_or_default(),
        }
    }
}
impl App {
    pub unsafe fn apply_style(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        let kind = [3i32, 3, 2, 1][self.style.mode as usize];
        self.blur =
            DwmSetWindowAttribute(self.hwnd, 38, &kind as *const _ as _, 4) >= 0 && kind != 1;
    }
    pub fn adjust(&mut self) {
        if let Some(n) = self.slider {
            if let Some(([x, _, w, _], _)) = self.hits.iter().find(|(_, a)| *a == Slider(n)) {
                let value = ((self.mouse.0 - *x) * 100 / *w).clamp(0, 100) as u8;
                if n == 0 {
                    self.style.shade = value
                } else {
                    self.style.shine = value
                }
            }
        }
    }
    pub fn settings(&self, c: &mut Canvas, w: i32, h: i32) {
        let x = (w - 546) / 2;
        let y = (h - 466) / 2;
        c.rect([x - 1, y - 1, 548, 468], 0x393939, 21);
        c.rect([x, y, 546, 466], 0x1d1d1d, 20);
        c.txt(
            [x + 26, y + 14, 360, 42],
            tr("Wygląd", "Appearance"),
            4,
            WHITE,
            0,
        );
        for (i, name) in ["Polski", "English"].iter().enumerate() {
            let b = [x + 310 + i as i32 * 83, y + 16, 79, 32];
            let selected = EN.load(Ordering::Relaxed) == (i == 1);
            c.rect(
                b,
                if selected {
                    SEL
                } else if inside(b, c.mouse) {
                    MID
                } else {
                    0x222222
                },
                9,
            );
            c.txt(b, name, 1, if selected { WHITE } else { DIM }, 1);
            c.hits.push((b, Language(i == 1)));
        }
        c.button([x + 492, y + 15, 34, 34], "\u{e711}", "", Confirm, false);
        c.txt(
            [x + 26, y + 55, 494, 28],
            tr("Tło okna", "Window background"),
            1,
            DIM,
            0,
        );
        for (n, title) in [
            "Liquid Glass",
            tr("Akryl", "Acrylic"),
            tr("Mika", "Mica"),
            tr("Jednolite", "Solid"),
        ]
        .iter()
        .enumerate()
        {
            let left = x + 26 + 126 * n as i32;
            let b = [left, y + 89, 116, 79];
            let active = self.style.mode == n as u8;
            c.rect(
                b,
                if active {
                    0x777777
                } else if inside(b, c.mouse) {
                    0x555555
                } else {
                    SEL
                },
                12,
            );
            c.rect(
                [left + 1, y + 90, 114, 77],
                if active { 0x383838 } else { 0x262626 },
                11,
            );
            c.txt(
                [left, y + 96, 116, 34],
                ["\u{e81e}", "\u{e91b}", "\u{e8b1}", "\u{e91f}"][n],
                3,
                WHITE,
                1,
            );
            c.txt([left, y + 128, 116, 28], title, 1, WHITE, 1);
            c.hits.push((b, Material(n as u8)));
        }
        let detail = if !self.blur && self.style.mode != 3 {
            tr(
                "Efekt DWM niedostępny. Użyto jednolitego tła.",
                "DWM effect unavailable. Using a solid background.",
            )
        } else {
            [
                tr(
                    "Rozmycie systemowe z refleksami na krawędziach.",
                    "System blur with soft edge highlights.",
                ),
                tr(
                    "Rozmycie zawartości za oknem przez Windows.",
                    "Windows blurs the content behind the window.",
                ),
                tr(
                    "Delikatne tło dopasowane do tapety pulpitu.",
                    "A subtle tint based on your desktop wallpaper.",
                ),
                tr(
                    "Ciemne tło bez przezroczystości.",
                    "Dark, opaque background.",
                ),
            ][self.style.mode as usize]
        };
        c.txt([x + 26, y + 172, 496, 28], detail, 1, DIM, 0);
        for (n, (label, v)) in [
            (tr("Przyciemnienie", "Dimming"), self.style.shade),
            (tr("Połysk", "Shine"), self.style.shine),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 209 + n as i32 * 68;
            c.txt([x + 26, top, 390, 24], label, 0, WHITE, 0);
            c.txt([x + 422, top, 96, 24], &format!("{v}%"), 1, DIM, 2);
            let len = 480 * v as i32 / 100;
            c.rect([x + 33, top + 38, 480, 4], SEL, 2);
            if len > 0 {
                c.rect([x + 33, top + 38, len, 4], WHITE, 2)
            }
            c.rect([x + 25 + len, top + 32, 16, 16], WHITE, 8);
            c.hits.push(([x + 33, top + 25, 480, 30], Slider(n)));
        }
        c.txt(
            [x + 26, y + 346, 109, 34],
            tr("Ikony plików", "File icons"),
            0,
            WHITE,
            0,
        );
        for (i, title) in [
            tr("Wbudowane", "Built-in"),
            "Windows",
            tr("Monochrom.", "Monochrome"),
        ]
        .into_iter()
        .enumerate()
        {
            let b = [x + 138 + i as i32 * 129, y + 346, 124, 34];
            let on = self.style.icons == i as u8;
            c.rect(
                b,
                if on {
                    SEL
                } else if inside(b, c.mouse) {
                    MID
                } else {
                    0x262626
                },
                9,
            );
            c.txt(b, title, 1, if on { WHITE } else { DIM }, 1);
            c.hits.push((b, IconMode(i as u8)));
        }
        c.rect([x + 25, y + 399, 496, 1], LINE, 0);
        c.button(
            [x + 19, y + 411, 219, 38],
            "\u{e777}",
            tr("Przywróć domyślne", "Restore defaults"),
            ResetStyle,
            false,
        );
        c.button(
            [x + 401, y + 411, 121, 38],
            "\u{e73e}",
            tr("Gotowe", "Done"),
            Confirm,
            true,
        );
    }
}

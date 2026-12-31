//! Appearance: the settings, their storage format and the settings sheet.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// 0 Liquid Glass, 1 Acrylic, 2 Mica, 3 solid.
    pub mode: u8,
    /// 0 built-in, 1 Windows, 2 monochrome.
    pub icons: u8,
    pub shade: u8,
    pub shine: u8,
    /// How strongly the rim of the glass bends what lies below.
    pub bend: u8,
    pub accent: u8,
}
const ACCENTS: [Col; 6] = [
    0xff3d8bff, 0xff8b6cff, 0xffff5c9a, 0xffff8a3d, 0xff2fbf86, 0xff8f9bb0,
];
impl Default for Style {
    fn default() -> Self {
        Self {
            mode: 0,
            icons: 0,
            shade: 32,
            shine: 52,
            bend: 60,
            accent: 0,
        }
    }
}
impl Style {
    pub fn parse(line: &str) -> Self {
        let v: Vec<Option<u8>> = line.split('|').map(|p| p.parse().ok()).collect();
        let at = |n: usize, max: u8| v.get(n).copied().flatten().filter(|v| *v <= max);
        let d = Self::default();
        Self {
            mode: at(1, 3).unwrap_or(d.mode),
            shade: at(2, 100).unwrap_or(d.shade),
            shine: at(3, 100).unwrap_or(d.shine),
            icons: at(4, 2).unwrap_or(d.icons),
            bend: at(6, 100).unwrap_or(d.bend),
            accent: at(7, 6).unwrap_or(d.accent),
        }
    }
    pub fn accent(&self) -> Col {
        ACCENTS
            .get(self.accent as usize)
            .copied()
            .unwrap_or_else(system_accent)
    }
}
fn system_accent() -> Col {
    static COLOR: std::sync::OnceLock<Col> = std::sync::OnceLock::new();
    *COLOR.get_or_init(|| unsafe {
        let (mut c, mut opaque) = (0, 0);
        if DwmGetColorizationColor(&mut c, &mut opaque) < 0 {
            return ACCENTS[0];
        }
        c | 0xff000000
    })
}
impl App {
    pub unsafe fn apply_style(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        let kind = [3i32, 3, 2, 1][self.style.mode as usize];
        self.blur =
            DwmSetWindowAttribute(self.hwnd, 38, &kind as *const _ as _, 4) >= 0 && kind != 1;
        self.dirty = true;
    }
    pub fn adjust(&mut self) {
        let Some(n) = self.slider else {
            return;
        };
        if let Some(([x, _, w, _], _)) = self.hits.iter().find(|(_, a)| *a == Slider(n)) {
            let value = ((self.mouse.0 - *x - 8) * 100 / (*w - 16)).clamp(0, 100) as u8;
            match n {
                0 => self.style.shade = value,
                1 => self.style.shine = value,
                _ => self.style.bend = value,
            }
        }
    }
    pub fn settings(&self, c: &mut Canvas, w: i32, h: i32) {
        let (bw, bh) = (560, 472);
        let x = (w - bw) / 2;
        let y = (h - bh) / 2;
        self.sheet(c, [x, y, bw, bh], 26);
        let accent = self.style.accent();
        let title = tr("Wygląd", "Appearance");
        c.txt([x + 28, y + 16, 220, 36], title, TITLE, WHITE, 0);
        let english = EN.load(Ordering::Relaxed);
        choice(
            c,
            [x + 310, y + 18, 176, 34],
            &["Polski", "English"],
            english as usize,
            accent,
            |n| Language(n == 1),
        );
        c.button([x + 502, y + 18, 34, 34], Sym::Close, "", Cancel, false);
        for (n, title) in [
            "Liquid Glass",
            tr("Akryl", "Acrylic"),
            tr("Mika", "Mica"),
            tr("Jednolite", "Solid"),
        ]
        .into_iter()
        .enumerate()
        {
            let b = [x + 26 + 128 * n as i32, y + 66, 120, 70];
            let on = self.style.mode == n as u8;
            // Each card shows its own material in small.
            let (top, low) = [
                (0x66ffffff, 0x14ffffff),
                (0x30ffffff, 0x30ffffff),
                (0x263d8bff, 0x268b6cff),
                (0xff242730, 0xff242730),
            ][n];
            c.fade2(b, top, low, 16);
            c.rim(b, 16, if n == 0 { 1. } else { 0.3 });
            if on {
                c.rect(b, alpha(accent, 42), 16);
                c.rim(b, 16, 1.3)
            } else if inside(b, c.mouse) {
                c.rect(b, MID, 16)
            }
            let font = if on { BOLD } else { BODY };
            c.txt(b, title, font, WHITE, 1);
            c.hits.push((b, Material(n as u8)))
        }
        let detail = if !self.blur && self.style.mode != 3 {
            tr(
                "Efekt DWM niedostępny. Użyto jednolitego tła.",
                "DWM effect unavailable. Using a solid background.",
            )
        } else {
            [
                tr(
                    "Soczewki, które zaginają i rozmywają to, co pod nimi.",
                    "Lenses that bend and blur what lies below them.",
                ),
                tr(
                    "Matowe szkło bez załamań. Rozmywa okna w tle.",
                    "Frosted glass without bending. Blurs the windows behind.",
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
        c.txt([x + 28, y + 142, 504, 24], detail, SMALL, DIM, 0);
        for (n, (label, v)) in [
            (tr("Przyciemnienie", "Dimming"), self.style.shade),
            (tr("Połysk", "Shine"), self.style.shine),
            (tr("Załamanie", "Refraction"), self.style.bend),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 176 + n as i32 * 42;
            c.txt([x + 28, top, 130, 32], label, BODY, WHITE, 0);
            c.txt([x + 480, top, 52, 32], &format!("{v}%"), SMALL, DIM, 2);
            let track = [x + 168, top + 13, 300, 6];
            let len = 300 * v as i32 / 100;
            c.rect(track, 0x30ffffff, 3);
            c.rect([track[0], track[1], len, 6], accent, 3);
            let knob = [track[0] + len - 13, top + 7, 26, 18];
            c.shadow(knob, 9, 6., 0.4);
            c.fade2(knob, 0xffffffff, 0xffdfe4ee, 9);
            c.hits.push(([track[0] - 8, top, 316, 32], Slider(n)))
        }
        let row = y + 308;
        let name = tr("Kolor", "Colour");
        c.txt([x + 28, row, 130, 34], name, BODY, WHITE, 0);
        for n in 0..=ACCENTS.len() {
            let b = [x + 168 + 44 * n as i32, row + 2, 30, 30];
            let col = ACCENTS.get(n).copied().unwrap_or_else(system_accent);
            c.rect(b, col, 15);
            c.rim(b, 15, 0.9);
            if n == ACCENTS.len() {
                c.sym(b, Sym::Pc, 15, WHITE)
            }
            if self.style.accent == n as u8 {
                let ring = [b[0] - 4, b[1] - 4, 38, 38];
                c.rect(ring, 0x40ffffff, 19);
                c.rim(ring, 19, 1.4)
            }
            c.hits.push((b, Accent(n as u8)))
        }
        let row = y + 356;
        let name = tr("Ikony plików", "File icons");
        c.txt([x + 28, row, 130, 34], name, BODY, WHITE, 0);
        choice(
            c,
            [x + 168, row, 364, 34],
            &[
                tr("Wbudowane", "Built-in"),
                "Windows",
                tr("Monochrom.", "Monochrome"),
            ],
            self.style.icons as usize,
            accent,
            |n| IconMode(n as u8),
        );
        c.rect([x + 26, y + 406, bw - 52, 1], LINE, 0);
        let b = [x + 22, y + 420, 190, 36];
        if inside(b, c.mouse) {
            c.rect(b, MID, 18)
        }
        let name = tr("Przywróć domyślne", "Restore defaults");
        c.txt(b, name, BODY, DIM, 1);
        c.hits.push((b, ResetStyle));
        let b = [x + bw - 146, y + 420, 120, 36];
        c.pill(b, tr("Gotowe", "Done"), Cancel, alpha(accent, 78))
    }
}
/// A row of options of which one is active.
fn choice(
    c: &mut Canvas,
    [x, y, w, h]: Box4,
    names: &[&str],
    on: usize,
    accent: Col,
    act: impl Fn(usize) -> Act,
) {
    c.rect([x, y, w, h], 0x3a000000, h / 2);
    let each = w / names.len() as i32;
    for (n, name) in names.iter().enumerate() {
        let b = [x + each * n as i32 + 2, y + 2, each - 4, h - 4];
        if n == on {
            c.rect(b, alpha(accent, 70), h / 2 - 2);
            c.rim(b, h / 2 - 2, 0.5)
        } else if inside(b, c.mouse) {
            c.rect(b, MID, h / 2 - 2)
        }
        c.txt(b, name, SMALL, if n == on { WHITE } else { DIM }, 1);
        c.hits.push((b, act(n)))
    }
}

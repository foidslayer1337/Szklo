//! Facts and text of the selected file, for the preview pane and Quick Look.
use super::*;
use std::io::{Read, Seek, SeekFrom};

#[derive(Default)]
pub struct Info {
    pub path: PathBuf,
    pub facts: Vec<(&'static str, String)>,
    pub text: Vec<String>,
    /// First visible line of the text in Quick Look.
    pub top: usize,
}
const PLAIN: &[&str] = &[
    "txt",
    "md",
    "log",
    "nfo",
    "srt",
    "csv",
    "tsv",
    "json",
    "xml",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "rs",
    "c",
    "cpp",
    "h",
    "hpp",
    "cs",
    "java",
    "js",
    "mjs",
    "ts",
    "jsx",
    "tsx",
    "vue",
    "go",
    "py",
    "ps1",
    "bat",
    "cmd",
    "sh",
    "lua",
    "php",
    "rb",
    "swift",
    "kt",
    "html",
    "htm",
    "css",
    "scss",
    "sql",
    "svg",
    "gradle",
    "properties",
    "gitignore",
    "env",
    "reg",
    "tex",
    "lock",
];
fn read_text(path: &Path) -> Option<Vec<String>> {
    let name = label(path).to_lowercase();
    let ext = extension(path);
    if !PLAIN.contains(&ext.as_str())
        && !["license", "readme", "makefile", "dockerfile", ".gitignore"].contains(&name.as_str())
    {
        return None;
    }
    let mut data = vec![];
    fs::File::open(path)
        .ok()?
        .take(256 * 1024)
        .read_to_end(&mut data)
        .ok()?;
    let text = match data.as_slice() {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        d if d.contains(&0) => return None,
        d => String::from_utf8_lossy(d.strip_prefix(b"\xef\xbb\xbf").unwrap_or(d)).into_owned(),
    };
    Some(
        text.lines()
            .take(4000)
            .map(|l| {
                l.chars()
                    .take(400)
                    .collect::<String>()
                    .replace('\t', "    ")
                    .replace(char::is_control, "")
            })
            .collect(),
    )
}
fn utf16(data: &[u8], read: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = data.as_chunks().0.iter().map(|c| read(*c)).collect();
    String::from_utf16_lossy(&units)
}
/// Pixel size from the header of common picture formats.
fn dimensions(path: &Path) -> Option<(u32, u32)> {
    let mut f = std::io::BufReader::new(fs::File::open(path).ok()?);
    let mut h = [0u8; 32];
    f.read_exact(&mut h).ok()?;
    let be32 = |n: usize| u32::from_be_bytes(h[n..n + 4].try_into().unwrap());
    let le32 = |n: usize| u32::from_le_bytes(h[n..n + 4].try_into().unwrap());
    let le16 = |n: usize| u16::from_le_bytes([h[n], h[n + 1]]) as u32;
    if h.starts_with(b"\x89PNG") {
        return Some((be32(16), be32(20)));
    }
    if h.starts_with(b"GIF8") {
        return Some((le16(6), le16(8)));
    }
    if h.starts_with(b"BM") {
        return Some((le32(18), (le32(22) as i32).unsigned_abs()));
    }
    if h.starts_with(b"RIFF") && &h[8..12] == b"WEBP" {
        return match &h[12..16] {
            b"VP8X" => {
                let at = |n: usize| le32(n) & 0xffffff;
                Some((at(24) + 1, at(27) + 1))
            }
            b"VP8 " => Some((le16(26) & 0x3fff, le16(28) & 0x3fff)),
            b"VP8L" => {
                let v = le32(21);
                Some(((v & 0x3fff) + 1, (v >> 14 & 0x3fff) + 1))
            }
            _ => None,
        };
    }
    if h.starts_with(&[0xff, 0xd8]) {
        let mut at = 2u64;
        for _ in 0..64 {
            f.seek(SeekFrom::Start(at)).ok()?;
            let mut m = [0u8; 9];
            f.read_exact(&mut m).ok()?;
            if m[0] != 0xff {
                return None;
            }
            if matches!(m[1], 0xc0..=0xcf) && !matches!(m[1], 0xc4 | 0xc8 | 0xcc) {
                let v = |n: usize| u16::from_be_bytes([m[n], m[n + 1]]) as u32;
                return Some((v(7), v(5)));
            }
            at += 2 + u16::from_be_bytes([m[2], m[3]]) as u64
        }
    }
    None
}
pub fn kind_name(i: &Item) -> String {
    if i.space.is_some() || (i.dir && i.path.parent().is_none()) {
        tr("Dysk", "Drive").into()
    } else if i.dir {
        "Folder".into()
    } else if i.ext.is_empty() {
        tr("Plik", "File").into()
    } else {
        i.ext.to_uppercase()
    }
}
pub fn stamp(t: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t)
        .format("%d.%m.%Y  %H:%M")
        .to_string()
}
fn load(path: &Path, cloud: bool, kind: String) -> Info {
    let mut info = Info {
        path: path.to_owned(),
        ..Info::default()
    };
    info.facts.push((tr("Typ", "Type"), kind));
    let Ok(m) = fs::symlink_metadata(path) else {
        return info;
    };
    if m.is_dir() {
        if let Ok(list) = fs::read_dir(path) {
            info.facts.push((
                tr("Zawartość", "Contents"),
                format!("{} {}", list.count(), tr("elem.", "items")),
            ))
        }
    } else {
        info.facts.push((tr("Rozmiar", "Size"), bytes(m.len())));
    }
    if !cloud && m.is_file() {
        if let Some((w, h)) = dimensions(path) {
            info.facts
                .push((tr("Wymiary", "Dimensions"), format!("{w} × {h}")))
        }
        info.text = read_text(path).unwrap_or_default()
    }
    if let Ok(t) = m.modified() {
        info.facts.push((tr("Zmieniono", "Modified"), stamp(t)))
    }
    if let Ok(t) = m.created() {
        info.facts.push((tr("Utworzono", "Created"), stamp(t)))
    }
    info
}
impl App {
    pub fn pane_open(&self, w: i32) -> bool {
        self.pane && w >= 1010
    }
    /// Load facts about the selected file when something shows them.
    pub fn follow(&mut self, w: i32) {
        if !(self.pane_open(w) || self.dialog == Some(Peek)) || self.bin() {
            return;
        }
        let Some(i) = self.chosen() else {
            return;
        };
        if self.info.path == i.path && !self.info.facts.is_empty() || self.info_wait == i.path {
            return;
        }
        let (path, cloud, kind, tx) = (i.path.clone(), i.cloud, kind_name(i), self.tx.clone());
        self.info_wait = path.clone();
        thread::spawn(move || {
            let info = load(&path, cloud, kind);
            let _ = tx.send(Event::Peeked(info));
        });
    }
    /// The single selected item.
    pub fn chosen(&self) -> Option<&Item> {
        (self.sel.len() == 1).then(|| self.items.get(*self.sel.first()?))?
    }
    /// A thumbnail of the exact pixel size, or the best icon.
    pub fn face(&mut self, c: &mut Canvas, n: usize, b: Box4, r: i32) {
        let i = &self.items[n];
        let short = b[2].min(b[3]);
        // Landscape pictures may use the width of the box. Steps keep a resize from asking anew.
        let side = if short > 24 && matches!(art::kind(&i.ext, i.dir, false), 2 | 4) {
            (c.px(b[2].max(b[3]).min(short * 8 / 5)) + 31) & !31
        } else {
            c.px(short)
        }
        .clamp(16, 2048) as u16;
        let faded = i.hidden || self.cut.contains(&i.path);
        let before = c.alpha;
        if faded {
            c.alpha /= 2
        }
        let small = b[2] <= 24;
        let shell = self.style.icons == 1;
        let own = matches!(i.ext.as_str(), "exe" | "lnk" | "ico" | "url" | "appref-ms");
        let drive = i.space.is_some() || i.path.parent().is_none();
        let key = if i.cloud || i.trash.is_some() || drive {
            None
        } else if !small || (shell && own) {
            let pictured =
                shell || own || matches!(art::kind(&i.ext, i.dir, false), 2 | 4 | 8..=11);
            pictured.then(|| thumbs::Key::File {
                path: i.path.clone(),
                stamp: i.date.map_or(0, |d| d.timestamp()),
                side,
                icon: shell || own,
            })
        } else if shell {
            Some(thumbs::Key::Ext(if i.dir {
                "/".into()
            } else {
                i.ext.clone()
            }))
        } else {
            None
        };
        let image = key.and_then(|k| self.thumbs.get(k));
        if let Some(m) = image {
            let photo = !small && !own && !i.dir;
            let at = c.picture(&m, b, if photo { r } else { 0 });
            if photo {
                c.rim(at, r, 0.35)
            }
        } else if self.style.icons == 2 {
            let sym = symbol(i);
            c.sym(b, sym, b[2].min(b[3]) * 4 / 5, 0xd8f0f2f8)
        } else {
            let side = b[2].min(b[3]);
            c.art(
                art::kind(&i.ext, i.dir, drive),
                b[0] + (b[2] - side) / 2,
                b[1] + (b[3] - side) / 2,
                side,
                256,
            )
        }
        c.alpha = before
    }
    pub fn draw_pane(&mut self, c: &mut Canvas, b: Box4) {
        c.panel(b, 20);
        let [x, y, w, h] = b;
        if c.skip(b) {
            return;
        }
        let Some(&n) = self.sel.first().filter(|_| self.sel.len() == 1) else {
            let text = match self.sel.len() {
                0 => tr(
                    "Zaznacz plik, aby zobaczyć podgląd",
                    "Select a file to preview it",
                )
                .into(),
                n => format!("{}: {n}", tr("Zaznaczone", "Selected")),
            };
            c.wrap([x + 24, y + h / 2 - 20, w - 48, 40], &text, SMALL, DIM);
            return;
        };
        let known = self.info.path == self.items[n].path;
        let wordy = known && !self.info.text.is_empty();
        let side = w - 40;
        let mut top = y + 20;
        if wordy {
            let area = [x + 14, top, w - 28, side];
            c.rect(area, 0x38000000, 12);
            let old = c.limit([area[0] + 10, area[1] + 8, area[2] - 14, area[3] - 14]);
            for (k, text) in self.info.text.iter().take(side as usize / 16).enumerate() {
                let line = [area[0] + 10, area[1] + 8 + 16 * k as i32, area[2] - 14, 16];
                c.txt(line, text, MONO, 0xc8eef1f8, 0)
            }
            c.restore(old);
        } else {
            let kind = &self.items[n];
            let icon = if kind.dir { side / 2 } else { side };
            self.face(
                c,
                n,
                [x + (w - icon) / 2, top + (side - icon) / 2, icon, icon],
                12,
            )
        }
        top += side + 14;
        let name = self.items[n].name.clone();
        c.wrap([x + 16, top, w - 32, 40], &name, BOLD, WHITE);
        top += 50;
        if known {
            let clip = c.limit([x, y, w, h - 12]);
            for (key, value) in &self.info.facts {
                c.txt([x + 18, top, 92, 24], key, SMALL, FAINT, 0);
                c.txt([x + 104, top, w - 120, 24], value, SMALL, WHITE, 2);
                top += 26
            }
            c.restore(clip)
        }
    }
    pub fn quick_look(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let Some(&n) = self.sel.first() else {
            return;
        };
        let b = [w / 2 - (w - 160) / 2, 40, w - 160, h - 80];
        self.sheet(c, b, 26);
        let [x, y, bw, bh] = b;
        let name = self.items[n].name.clone();
        c.txt([x + 70, y + 8, bw - 140, 36], &name, BOLD, WHITE, 1);
        c.button([x + 12, y + 9, 34, 34], Sym::Close, "", Cancel, false);
        c.button([x + bw - 46, y + 9, 34, 34], Sym::Open, "", Open, false);
        let known = self.info.path == self.items[n].path;
        let body = [x + 66, y + 52, bw - 132, bh - 96];
        if known && !self.info.text.is_empty() {
            c.rect(body, 0x40000000, 14);
            let rows = (body[3] - 20) / 17;
            let len = self.info.text.len();
            self.info.top = self.info.top.min(len.saturating_sub(rows as usize));
            let old = c.limit([body[0] + 6, body[1] + 8, body[2] - 16, body[3] - 16]);
            let lines = self.info.text.iter().enumerate().skip(self.info.top);
            for (k, (n, line)) in lines.take(rows as usize).enumerate() {
                let y = body[1] + 10 + 17 * k as i32;
                c.txt(
                    [body[0] + 4, y, 40, 17],
                    &(n + 1).to_string(),
                    MONO,
                    FAINT,
                    2,
                );
                c.txt([body[0] + 58, y, body[2] - 72, 17], line, MONO, WHITE, 0)
            }
            c.restore(old)
        } else {
            let photo = matches!(art::kind(&self.items[n].ext, false, false), 2 | 4 | 8);
            let area = if photo && !self.items[n].dir {
                body
            } else {
                let side = body[2].min(body[3]).min(200);
                [
                    body[0] + (body[2] - side) / 2,
                    body[1] + (body[3] - side) / 2,
                    side,
                    side,
                ]
            };
            self.face(c, n, area, 10)
        }
        for (x, sym, a) in [
            (x + 14, Sym::Back, PeekStep(false)),
            (x + bw - 52, Sym::Next, PeekStep(true)),
        ] {
            c.button([x, y + bh / 2 - 19, 38, 38], sym, "", a, false)
        }
        if known {
            let mut facts: Vec<&str> = self.info.facts.iter().map(|f| f.1.as_str()).collect();
            if facts.len() > 3 {
                // The creation date is in the pane and in Properties.
                facts.pop();
            }
            let line = [x + 40, y + bh - 38, bw - 80, 28];
            c.txt(line, &facts.join("     "), SMALL, DIM, 1)
        }
    }
}
pub fn symbol(i: &Item) -> Sym {
    match art::kind(&i.ext, i.dir, i.space.is_some()) {
        0 => Sym::Folder,
        1 => Sym::Drive,
        2 => Sym::Image,
        3 => Sym::Music,
        4 => Sym::Video,
        5 => Sym::Zip,
        6 => Sym::Window,
        12..=14 => Sym::Terminal,
        15 => Sym::Link,
        _ => Sym::File,
    }
}

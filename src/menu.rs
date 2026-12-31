//! Pop-up menus drawn on the same glass as the rest of the window.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Context,
    Pin(usize),
    Tab(usize),
    Bin,
    New,
    View,
}
pub struct Popup {
    pub at: (i32, i32),
    pub kind: Kind,
    /// Entry chosen with the arrow keys.
    pub hot: Option<usize>,
}
enum Entry {
    /// Symbols side by side.
    Tools(Vec<(Sym, Act, bool)>),
    Item {
        sym: Sym,
        name: &'static str,
        hint: &'static str,
        act: Act,
        on: bool,
    },
    Line,
}
use Entry::{Line as Gap, Tools};
fn item(sym: Sym, name: &'static str, hint: &'static str, act: Act) -> Entry {
    Entry::Item {
        sym,
        name,
        hint,
        act,
        on: false,
    }
}
fn check(sym: Sym, name: &'static str, hint: &'static str, act: Act, on: bool) -> Entry {
    Entry::Item {
        sym,
        name,
        hint,
        act,
        on,
    }
}
const WIDTH: i32 = 296;
impl App {
    pub fn popup(&mut self, kind: Kind, at: (i32, i32)) {
        self.menu = Some(Popup {
            at,
            kind,
            hot: None,
        });
        self.pop.snap(if self.smooth { 0. } else { 1. });
        self.pop.to = 1.;
        self.dirty = true
    }
    fn entries(&self, kind: Kind) -> Vec<Entry> {
        let pin = |p: &Path| {
            if self.pins.iter().any(|d| d == p) {
                tr("Odepnij z szybkiego dostępu", "Unpin from Quick access")
            } else {
                tr("Przypnij do szybkiego dostępu", "Pin to Quick access")
            }
        };
        let open = || item(Sym::Open, tr("Otwórz", "Open"), "Enter", Open);
        let props = || {
            item(
                Sym::Info,
                tr("Właściwości", "Properties"),
                "Alt+Enter",
                Props,
            )
        };
        let more = || {
            item(
                Sym::More,
                tr("Menu systemu Windows…", "Windows menu…"),
                "Shift+F10",
                Native,
            )
        };
        let terminal = || {
            item(
                Sym::Terminal,
                tr("Otwórz terminal tutaj", "Open terminal here"),
                "Ctrl+`",
                Terminal,
            )
        };
        let fresh = || item(Sym::Refresh, tr("Odśwież", "Refresh"), "F5", Refresh);
        let new_tab = |a| {
            item(
                Sym::OpenTab,
                tr("Otwórz w nowej karcie", "Open in new tab"),
                "",
                a,
            )
        };
        match kind {
            Kind::New => vec![
                item(
                    Sym::NewFolder,
                    tr("Nowy folder", "New folder"),
                    "Ctrl+Shift+N",
                    New,
                ),
                item(
                    Sym::NewFile,
                    tr("Nowy plik tekstowy", "New text file"),
                    "",
                    NewFile,
                ),
                Gap,
                item(Sym::OpenTab, tr("Nowa karta", "New tab"), "Ctrl+T", NewTab),
                item(
                    Sym::Undo,
                    tr("Przywróć zamkniętą kartę", "Reopen closed tab"),
                    "Ctrl+Shift+T",
                    Reopen,
                ),
                item(Sym::Window, tr("Nowe okno", "New window"), "Ctrl+N", Window),
                Gap,
                terminal(),
            ],
            Kind::View => {
                let view = |n| (View(n), self.view == n);
                let mut v = vec![
                    Tools(
                        [Sym::List, Sym::Apps, Sym::Grid, Sym::Image]
                            .into_iter()
                            .enumerate()
                            .map(|(n, s)| (s, view(n as u8).0, view(n as u8).1))
                            .collect(),
                    ),
                    Gap,
                ];
                for (n, name) in [
                    tr("Według nazwy", "By name"),
                    tr("Według daty", "By date"),
                    tr("Według rozmiaru", "By size"),
                    tr("Według typu", "By type"),
                ]
                .into_iter()
                .enumerate()
                {
                    let sym = [Sym::Sort, Sym::Refresh, Sym::Size, Sym::File][n];
                    v.push(check(sym, name, "", Sort(n), self.sort == n))
                }
                v.extend([
                    Gap,
                    check(
                        Sym::Pane,
                        tr("Panel podglądu", "Preview pane"),
                        "Alt+P",
                        Pane,
                        self.pane,
                    ),
                    check(
                        Sym::Eye,
                        tr("Ukryte pliki", "Hidden files"),
                        "Ctrl+H",
                        Hidden,
                        self.hidden,
                    ),
                    check(
                        Sym::Size,
                        tr("Rozmiary folderów", "Folder sizes"),
                        "",
                        Sizes,
                        self.sizes,
                    ),
                    Gap,
                    item(
                        Sym::SelectAll,
                        tr("Zaznacz wszystko", "Select all"),
                        "Ctrl+A",
                        All,
                    ),
                    item(
                        Sym::Invert,
                        tr("Odwróć zaznaczenie", "Invert selection"),
                        "Ctrl+Shift+I",
                        Invert,
                    ),
                ]);
                v
            }
            Kind::Pin(n) => vec![
                item(Sym::Open, tr("Otwórz", "Open"), "", Pin(n)),
                item(
                    Sym::Pin,
                    tr("Odepnij z szybkiego dostępu", "Unpin from Quick access"),
                    "",
                    Unpin(n),
                ),
            ],
            Kind::Tab(n) => vec![
                item(
                    Sym::Close,
                    tr("Zamknij kartę", "Close tab"),
                    "Ctrl+W",
                    CloseTab(n),
                ),
                item(
                    Sym::Undo,
                    tr("Przywróć zamkniętą kartę", "Reopen closed tab"),
                    "Ctrl+Shift+T",
                    Reopen,
                ),
                item(Sym::Plus, tr("Nowa karta", "New tab"), "Ctrl+T", NewTab),
            ],
            Kind::Bin => vec![item(Sym::Open, tr("Otwórz", "Open"), "", Bin)],
            Kind::Context if self.bin() => {
                let mut v = vec![];
                if !self.sel.is_empty() {
                    v = vec![
                        item(Sym::Undo, tr("Przywróć", "Restore"), "", Restore),
                        item(
                            Sym::Trash,
                            tr("Usuń na stałe", "Delete permanently"),
                            "Del",
                            Erase,
                        ),
                        Gap,
                    ]
                }
                v.push(item(
                    Sym::Trash,
                    tr("Opróżnij Kosz", "Empty Recycle Bin"),
                    "",
                    EmptyBin,
                ));
                v.push(fresh());
                v.push(props());
                v
            }
            Kind::Context if self.sel.is_empty() => {
                let mut v = vec![];
                if self.real() {
                    if clip::has_files() {
                        v.push(item(Sym::Paste, tr("Wklej", "Paste"), "Ctrl+V", Paste))
                    }
                    if !self.undo.is_empty() {
                        v.push(item(Sym::Undo, tr("Cofnij", "Undo"), "Ctrl+Z", Undo))
                    }
                    if !self.redo.is_empty() {
                        v.push(item(Sym::Redo, tr("Ponów", "Redo"), "Ctrl+Y", Redo))
                    }
                    if !v.is_empty() {
                        v.push(Gap)
                    }
                    v.extend([
                        item(
                            Sym::NewFolder,
                            tr("Nowy folder", "New folder"),
                            "Ctrl+Shift+N",
                            New,
                        ),
                        item(
                            Sym::NewFile,
                            tr("Nowy plik tekstowy", "New text file"),
                            "",
                            NewFile,
                        ),
                        terminal(),
                        Gap,
                        item(Sym::Pin, pin(&self.path), "", TogglePin),
                    ])
                }
                v.push(fresh());
                if self.real() {
                    v.extend([props(), more()])
                }
                v
            }
            Kind::Context => {
                let one = self.chosen();
                let dir = one.is_some_and(|i| i.dir);
                let ext = one.map_or("", |i| i.ext.as_str());
                let mut v = vec![];
                if self.real() {
                    v = vec![
                        Tools(vec![
                            (Sym::Cut, Cut, false),
                            (Sym::Copy, Copy, false),
                            (Sym::Paste, Paste, false),
                            (Sym::Rename, Rename, false),
                            (Sym::Trash, Delete, false),
                        ]),
                        Gap,
                    ]
                }
                v.push(open());
                if dir {
                    v.push(new_tab(OpenTab))
                } else if one.is_some() {
                    v.push(item(
                        Sym::Apps,
                        tr("Otwórz za pomocą…", "Open with…"),
                        "Ctrl+Shift+O",
                        OpenWith,
                    ));
                    if matches!(ext, "exe" | "bat" | "cmd" | "msi") {
                        v.push(item(
                            Sym::Shield,
                            tr("Uruchom jako administrator", "Run as administrator"),
                            "",
                            RunAs,
                        ))
                    }
                }
                if self.found && one.is_some() {
                    v.push(item(
                        Sym::Folder,
                        tr("Pokaż w folderze", "Show in folder"),
                        "",
                        Reveal,
                    ))
                }
                if self.real() {
                    v.push(item(
                        Sym::Eye,
                        tr("Szybki podgląd", "Quick look"),
                        tr("Spacja", "Space"),
                        Peek,
                    ))
                }
                v.push(Gap);
                v.push(item(
                    Sym::Link,
                    tr("Kopiuj jako ścieżkę", "Copy as path"),
                    "Ctrl+Shift+C",
                    CopyPath,
                ));
                if self.real() {
                    v.extend([
                        item(Sym::Copy, tr("Duplikuj", "Duplicate"), "", Duplicate),
                        item(
                            Sym::Link,
                            tr("Utwórz skrót", "Create shortcut"),
                            "",
                            Shortcut,
                        ),
                    ]);
                    if ops::archive(ext) {
                        v.push(item(
                            Sym::Unzip,
                            tr("Wypakuj do folderu", "Extract to folder"),
                            "",
                            Unzip,
                        ))
                    } else {
                        v.push(item(
                            Sym::Zip,
                            tr("Spakuj do ZIP", "Compress to ZIP"),
                            "",
                            Zip,
                        ))
                    }
                }
                if let Some(p) = self.target() {
                    v.push(item(Sym::Pin, pin(&p), "", TogglePin));
                    v.push(terminal())
                }
                v.push(Gap);
                v.push(props());
                v.push(more());
                v
            }
        }
    }
    fn menu_box(&self, list: &[Entry], w: i32, h: i32) -> (Box4, i32) {
        let size = |row: i32| {
            16 + list
                .iter()
                .map(|e| match e {
                    Tools(_) => 42,
                    Entry::Item { .. } => row,
                    Gap => 9,
                })
                .sum::<i32>()
        };
        // A tall menu in a low window gets tighter rows.
        let row = (26..=34).rev().find(|&r| size(r) <= h - 16).unwrap_or(26);
        let height = size(row);
        let (x, y) = self.menu.as_ref().map_or((0, 0), |m| m.at);
        (
            [
                x.min(w - WIDTH - 8).max(8),
                y.min(h - height - 8).max(8),
                WIDTH,
                height,
            ],
            row,
        )
    }
    fn acts(&self) -> Vec<Act> {
        let Some(m) = &self.menu else {
            return vec![];
        };
        self.entries(m.kind)
            .iter()
            .filter_map(|e| match e {
                Entry::Item { act, .. } => Some(*act),
                _ => None,
            })
            .collect()
    }
    pub unsafe fn menu_key(&mut self, k: u32) {
        let acts = self.acts();
        let Some(m) = self.menu.as_mut().filter(|_| !acts.is_empty()) else {
            return;
        };
        let n = acts.len();
        match k {
            27 | 18 => self.menu = None,
            38 => m.hot = Some(m.hot.map_or(n - 1, |h| (h + n - 1) % n)),
            40 | 9 => m.hot = Some(m.hot.map_or(0, |h| (h + 1) % n)),
            13 | 32 => {
                if let Some(h) = m.hot {
                    self.act(acts[h])
                }
            }
            _ => (),
        }
    }
    pub fn draw_menu(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let Some(m) = &self.menu else {
            return;
        };
        let list = self.entries(m.kind);
        let (b, row) = self.menu_box(&list, w, h);
        let inset = ((1. - self.pop.v) * 10.) as i32;
        c.lens(
            [
                b[0] + inset,
                b[1] + inset / 2,
                b[2] - 2 * inset,
                b[3] - inset,
            ],
            20,
            Glass::SHEET,
        );
        c.hits.push((b, Idle));
        let accent = self.style.accent();
        let x = b[0] + 8;
        let wide = WIDTH - 16;
        let mut y = b[1] + 8;
        let mut n = 0;
        for e in list {
            match e {
                Tools(tools) => {
                    let each = wide / tools.len() as i32;
                    for (k, (sym, a, on)) in tools.into_iter().enumerate() {
                        let b = [x + k as i32 * each + 2, y + 2, each - 4, 36];
                        if on {
                            c.rect(b, alpha(accent, 55), 13)
                        } else if inside(b, c.mouse) {
                            c.rect(b, MID, 13)
                        }
                        c.sym(b, sym, 19, WHITE);
                        c.hits.push((b, a))
                    }
                    y += 42
                }
                Gap => {
                    c.rect([x + 10, y + 4, wide - 20, 1], LINE, 0);
                    y += 9
                }
                Entry::Item {
                    sym,
                    name,
                    hint,
                    act,
                    on,
                } => {
                    let b = [x, y, wide, row];
                    if inside(b, c.mouse) || m.hot == Some(n) {
                        c.rect(b, SEL, 12)
                    }
                    c.sym([x + 6, y, 28, row], sym, 17, 0xd8f0f2f8);
                    c.txt([x + 42, y, wide - 50, row], name, BODY, WHITE, 0);
                    if on {
                        c.sym([x + wide - 34, y, 28, row], Sym::Check, 16, light(accent))
                    } else if !hint.is_empty() {
                        c.txt([x + 150, y, wide - 162, row], hint, SMALL, FAINT, 2)
                    }
                    c.hits.push((b, act));
                    y += row;
                    n += 1
                }
            }
        }
    }
}

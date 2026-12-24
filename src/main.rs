#![windows_subsystem = "windows"]
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    mem::zeroed,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{atomic::Ordering, mpsc::*},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    Storage::FileSystem::*,
    System::{Com::*, LibraryLoader::*},
    UI::{
        Controls::MARGINS, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
    },
};
mod glass;
use glass::*;
mod builtin;
mod drag;
mod icons;
mod open_with;
mod preview;
mod tabs;
use tabs::*;
static EN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn tr(pl: &'static str, en: &'static str) -> &'static str {
    if EN.load(Ordering::Relaxed) {
        en
    } else {
        pl
    }
}
mod clip;
mod model;
mod paint;
use model::*;
use paint::*;
fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn rename(p: &Path, to: &Path) -> std::io::Result<()> {
    if unsafe { MoveFileW(wide(p).as_ptr(), wide(to).as_ptr()) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Language(bool),
    IconMode(u8),
    Tab(usize),
    CloseTab(usize),
    NewTab,
    OpenTab,
    PrevTab,
    NextTab,
    Settings,
    Material(u8),
    Slider(usize),
    ResetStyle,
    Search,
    ClearSearch,
    Back,
    Forward,
    Up,
    Refresh,
    Address,
    Computer,
    Pin(usize),
    Unpin(usize),
    TogglePin,
    Row(usize),
    Sort(usize),
    Hidden,
    Sizes,
    New,
    Min,
    Max,
    Close,
    Open,
    OpenWith,
    UseApp(usize),
    BrowseApp,
    AppStep(bool),
    AppPage(bool),
    Copy,
    Cut,
    Paste,
    Delete,
    Rename,
    Props,
    CopyPath,
    All,
    Cancel,
    Confirm,
    Menu,
    Empty,
    Scroll,
}
use Act::*;
enum Event {
    Apps(u64, Vec<String>),
    LaunchFailed,
    IconReady(String, Option<icons::Icon>),
    Changed(usize),
    List(usize, std::io::Result<Vec<Item>>),
    Size(usize, usize, Option<u64>),
    Done(Result<(), String>),
    Info(u64, Option<u64>),
}
#[derive(Clone)]
struct Wake(Sender<Event>, usize);
impl Wake {
    fn send(&self, event: Event) -> Result<(), SendError<Event>> {
        self.0.send(event)?;
        unsafe {
            PostMessageW(self.1 as HWND, WM_APP, 0, 0);
        }
        Ok(())
    }
}
struct App {
    icons: Option<icons::Cache>,
    tabs: Vec<TabState>,
    active: usize,
    first: usize,
    drop_on: Option<Act>,
    press: Option<((i32, i32), usize, bool)>,
    dragging: bool,
    canvas: Option<Canvas>,
    dirty: u8,
    wheel: isize,
    hwnd: HWND,
    blur: bool,
    style: Style,
    slider: Option<usize>,
    query: String,
    searching: bool,
    tx: Wake,
    rx: Receiver<Event>,
    path: PathBuf,
    downloads: PathBuf,
    pins: Vec<PathBuf>,
    config: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    items: Vec<Item>,
    rows: Vec<(usize, bool)>,
    indices: Vec<usize>,
    sel: BTreeSet<usize>,
    focus: usize,
    anchor: usize,
    restore: Option<(usize, BTreeSet<PathBuf>)>,
    hidden: bool,
    sizes: bool,
    sort: usize,
    rev: bool,
    scroll: usize,
    page: usize,
    hits: Vec<(Box4, Act)>,
    mouse: (i32, i32),
    scale: f32,
    menu: Option<(i32, i32)>,
    pin_menu: Option<usize>,
    dialog: Option<Act>,
    chooser: Option<open_with::Chooser>,
    recent_apps: std::collections::BTreeMap<std::ffi::OsString, PathBuf>,
    input: String,
    replace: bool,
    cursor: usize,
    note: String,
    busy: bool,
    loading: bool,
    prop: u64,
    info: String,
    drag: bool,
    side: usize,
}
impl App {
    unsafe fn new(hwnd: HWND, blur: bool) -> Self {
        let (tx, rx) = channel();
        let downloads = known(&FOLDERID_Downloads, "Downloads");
        let config = known(&FOLDERID_LocalAppData, "AppData/Local")
            .join("Szklo")
            .join("ustawienia.txt");
        let mut pins = vec![
            known(&FOLDERID_Desktop, "Desktop"),
            downloads.clone(),
            known(&FOLDERID_Documents, "Documents"),
            known(&FOLDERID_Pictures, "Pictures"),
            known(&FOLDERID_Music, "Music"),
            known(&FOLDERID_Videos, "Videos"),
        ];
        let mut style = Style::default();
        let mut hidden = false;
        let mut sizes = false;
        if let Ok(data) = fs::read_to_string(&config) {
            let mut lines = data.lines();
            if let Some(mode) = lines.next() {
                EN.store(mode.ends_with("|en"), Ordering::Relaxed);
                style = Style::parse(mode);
                hidden = mode.contains('h');
                sizes = mode.contains('s');
                pins = lines.filter(|s| !s.is_empty()).map(PathBuf::from).collect()
            }
        }
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .and_then(|p| std::path::absolute(p).ok())
            .filter(|p| p.is_dir())
            .unwrap_or_default();
        let tx = Wake(tx, hwnd as usize);
        let mut a = Self {
            icons: (style.icons == 1).then(|| icons::Cache::new(tx.clone())),
            tabs: vec![TabState::default()],
            active: 0,
            first: 0,
            drop_on: None,
            press: None,
            dragging: false,
            canvas: None,
            dirty: 2,
            wheel: 0,
            hwnd,
            blur,
            style,
            slider: None,
            query: String::new(),
            searching: false,
            tx,
            rx,
            path,
            downloads,
            pins,
            config,
            restore: None,
            hidden,
            sizes,
            back: vec![],
            forward: vec![],
            items: vec![],
            rows: vec![],
            indices: vec![],
            sel: BTreeSet::new(),
            focus: 0,
            anchor: 0,
            sort: 0,
            rev: false,
            scroll: 0,
            page: 10,
            hits: vec![],
            mouse: (-1, -1),
            scale: GetDpiForWindow(hwnd) as f32 / 96.,
            menu: None,
            pin_menu: None,
            dialog: None,
            chooser: None,
            recent_apps: Default::default(),
            input: String::new(),
            replace: false,
            cursor: 0,
            note: String::new(),
            busy: false,
            loading: false,
            prop: 0,
            info: String::new(),
            drag: false,
            side: 0,
        };
        a.apply_style();
        a.load();
        a
    }
    fn save(&mut self) {
        let mut s = format!(
            "{}{}|{}|{}|{}|{}|{}\n",
            if self.hidden { "h" } else { "" },
            if self.sizes { "s" } else { "" },
            self.style.mode,
            self.style.shade,
            self.style.shine,
            self.style.icons,
            tr("pl", "en")
        );
        for p in &self.pins {
            s.push_str(&p.to_string_lossy());
            s.push('\n')
        }
        if fs::create_dir_all(self.config.parent().unwrap())
            .and_then(|_| fs::write(&self.config, s))
            .is_err()
        {
            self.note = tr("Nie udało się zapisać ustawień", "Could not save settings").into()
        }
    }
    fn pc(&self) -> bool {
        self.path.as_os_str().is_empty()
    }
    fn grouped(&self) -> bool {
        self.path == self.downloads
    }
    fn go(&mut self, p: PathBuf) {
        self.searching = false;
        self.query.clear();
        if self.path != p {
            self.forward.clear();
            self.back.push(std::mem::replace(&mut self.path, p));
            self.sort = if self.grouped() { 1 } else { 0 };
            self.rev = false
        }
        self.load()
    }
    fn refresh(&mut self) {
        let state = (self.scroll, self.paths().into_iter().collect());
        self.load();
        self.restore = Some(state)
    }
    fn load(&mut self) {
        self.restore = None;
        if !self.hwnd.is_null() {
            unsafe {
                KillTimer(self.hwnd, 2);
            }
        }
        let g = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
        self.sel.clear();
        self.hits.clear();
        self.items = vec![];
        self.rows = vec![];
        self.indices = vec![];
        self.scroll = 0;
        self.anchor = 0;
        self.focus = 0;
        self.note.clear();
        self.loading = true;
        self.menu = None;
        self.dialog = None;
        self.chooser = None;
        let (p, hidden, dl, sort, rev, sizes, tx) = (
            self.path.clone(),
            self.hidden,
            self.grouped(),
            self.sort,
            self.rev,
            self.sizes && !self.pc(),
            self.tx.clone(),
        );
        thread::spawn(move || {
            if !p.as_os_str().is_empty() && tx.1 != 0 {
                let watched = p.clone();
                let notify = tx.clone();
                thread::spawn(move || watch(&watched, g, notify));
            }
            let result = scan(&p, hidden, dl, sort, rev, g);
            if cancelled(g) {
                return;
            }
            let dirs: Vec<_> = if sizes {
                result
                    .as_ref()
                    .ok()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .filter(|(_, i)| i.dir)
                    .map(|(n, i)| (n, i.path.clone()))
                    .collect()
            } else {
                vec![]
            };
            if tx.send(Event::List(g, result)).is_err() {
                return;
            }
            for (n, d) in dirs {
                if cancelled(g) {
                    break;
                }
                let _ = tx.send(Event::Size(g, n, total(&d, g)));
            }
        });
    }
    fn filter(&mut self) {
        self.sel.clear();
        self.hits.clear();
        self.scroll = 0;
        self.indices.clear();
        self.rows.clear();
        let q = self.query.to_lowercase();
        let grouped = self.grouped();
        let mut last = None;
        for (n, i) in self.items.iter().enumerate() {
            if !q.is_empty() && !i.name.to_lowercase().contains(&q) {
                continue;
            }
            if grouped && last != Some(day(i)) {
                self.rows.push((n, true));
                last = Some(day(i))
            }
            self.indices.push(n);
            self.rows.push((n, false))
        }
        self.focus = self.indices.first().copied().unwrap_or(0);
        self.anchor = self.focus;
    }
    fn poll(&mut self) -> bool {
        let mut dirty = false;
        while let Ok(e) = self.rx.try_recv() {
            dirty = true;
            match e {
                Event::IconReady(ext, icon) => {
                    if let Some(cache) = &mut self.icons {
                        cache.accept(ext, icon)
                    }
                }
                Event::Changed(g) if !cancelled(g) => unsafe {
                    SetTimer(self.hwnd, 2, 350, None);
                },
                Event::List(g, r) if !cancelled(g) => {
                    self.loading = false;
                    match r {
                        Ok(v) => {
                            self.items = v;
                            self.filter();
                            if let Some((pos, selected)) = self.restore.take() {
                                self.scroll = pos;
                                if !selected.is_empty() {
                                    self.sel = self
                                        .indices
                                        .iter()
                                        .copied()
                                        .filter(|&n| selected.contains(&self.items[n].path))
                                        .collect();
                                    if let Some(&first) = self.sel.first() {
                                        self.anchor = first;
                                        self.focus = first
                                    }
                                }
                            }
                        }
                        Err(e) => self.note = e.to_string(),
                    }
                }
                Event::Size(g, n, s) if !cancelled(g) => self.items[n].size = s,
                Event::Apps(id, names) => {
                    if let Some(p) = self.chooser.as_mut().filter(|p| p.id == id) {
                        p.ready(names)
                    }
                }
                Event::LaunchFailed => {
                    self.note = tr(
                        "Nie udało się otworzyć pliku w tej aplikacji",
                        "Could not open the file in this app",
                    )
                    .into()
                }
                Event::Done(r) => {
                    self.busy = false;
                    self.refresh();
                    if let Err(e) = r {
                        self.note = e
                    }
                }
                Event::Info(t, s) if t == self.prop => {
                    self.info = s
                        .map(|n| format!("{}  ({n} B)", bytes(n)))
                        .unwrap_or_else(|| tr("Niedostępny", "Unavailable").into())
                }
                _ => (),
            }
        }
        dirty
    }
    fn paths(&self) -> Vec<PathBuf> {
        self.sel
            .iter()
            .map(|&n| self.items[n].path.clone())
            .collect()
    }
    fn select(&mut self, n: usize, ctrl: bool, shift: bool) {
        if n >= self.items.len() {
            return;
        }
        self.focus = n;
        if !ctrl {
            self.sel.clear()
        }
        if shift {
            self.sel.extend(
                self.indices
                    .iter()
                    .copied()
                    .filter(|v| (n.min(self.anchor)..=n.max(self.anchor)).contains(v)),
            )
        } else {
            self.anchor = n;
            if !self.sel.insert(n) {
                self.sel.remove(&n);
            }
        }
        let row = self
            .rows
            .binary_search_by_key(&(n, true), |&(k, header)| (k, !header))
            .unwrap_or(0);
        if row < self.scroll {
            self.scroll = row
        } else if row >= self.scroll + self.page {
            self.scroll = row + 1 - self.page
        }
    }
    fn work(&mut self, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Done(f()));
        });
    }
    fn target(&self) -> Option<PathBuf> {
        if self.sel.len() == 1 {
            let i = &self.items[*self.sel.first()?];
            return i.dir.then(|| i.path.clone());
        }
        (self.sel.is_empty() && !self.pc()).then(|| self.path.clone())
    }
    fn edit(&mut self, a: Act, s: String) {
        self.dialog = Some(a);
        self.cursor = s.len();
        self.input = s;
        self.replace = true;
        self.note.clear()
    }
    unsafe fn act(&mut self, a: Act) {
        self.menu = None;
        let one = self.sel.first().map(|&n| &self.items[n]);
        match a {
            IconMode(n) => {
                if n != self.style.icons {
                    self.style.icons = n;
                    self.icons = (n == 1).then(|| icons::Cache::new(self.tx.clone()));
                    self.save()
                }
            }
            Language(en) => {
                EN.store(en, Ordering::Relaxed);
                self.note.clear();
                self.save()
            }
            NewTab => self.add_tab(PathBuf::new()),
            Tab(n) => self.switch(n),
            CloseTab(n) => self.close_tab(n),
            PrevTab => self.cycle(true),
            NextTab => self.cycle(false),
            OpenTab => {
                if let Some(p) = self.target() {
                    self.add_tab(p)
                }
            }
            Settings => {
                self.dialog = Some(Settings);
                self.searching = false
            }
            Material(v) => {
                self.style.mode = v;
                self.apply_style();
                self.save()
            }
            ResetStyle => {
                self.style = Style::default();
                self.icons = None;
                self.apply_style();
                self.save()
            }
            Slider(n) => {
                self.slider = Some(n);
                SetCapture(self.hwnd);
                self.adjust()
            }
            Search => self.searching = true,
            ClearSearch => {
                self.searching = false;
                self.query.clear();
                self.filter()
            }
            Back => {
                self.query.clear();
                self.searching = false;
                if let Some(p) = self.back.pop() {
                    self.forward.push(std::mem::replace(&mut self.path, p));
                    self.load()
                }
            }
            Forward => {
                self.query.clear();
                self.searching = false;
                if let Some(p) = self.forward.pop() {
                    self.back.push(std::mem::replace(&mut self.path, p));
                    self.load()
                }
            }
            Up => {
                if !self.pc() {
                    self.go(self.path.parent().unwrap_or(Path::new("")).to_owned())
                }
            }
            Computer => self.go(PathBuf::new()),
            Pin(n) => {
                if let Some(p) = self.pins.get(n) {
                    self.go(p.clone())
                }
            }
            Unpin(n) if n < self.pins.len() => {
                self.pins.remove(n);
                self.save()
            }
            TogglePin => {
                if let Some(p) = self.target() {
                    if self.pins.contains(&p) {
                        self.pins.retain(|d| *d != p)
                    } else {
                        self.pins.push(p)
                    }
                    self.side = 0;
                    self.save()
                }
            }
            Refresh => self.refresh(),
            Hidden | Sizes => {
                if a == Hidden {
                    self.hidden = !self.hidden
                } else {
                    self.sizes = !self.sizes
                }
                self.load();
                self.save()
            }
            Sort(n) => {
                self.rev = self.sort == n && !self.rev;
                self.sort = n;
                self.load()
            }
            All => self.sel = self.indices.iter().copied().collect(),
            OpenWith | BrowseApp | UseApp(_) | AppStep(_) | AppPage(_) => self.app_action(a),
            Open => {
                if let Some(i) = one {
                    if i.dir {
                        self.go(i.path.clone())
                    } else if ShellExecuteW(
                        self.hwnd,
                        null(),
                        wide(&i.path).as_ptr(),
                        null(),
                        wide(&self.path).as_ptr(),
                        SW_SHOWNORMAL,
                    ) as usize
                        <= 32
                    {
                        self.note = tr("Nie udało się otworzyć pliku", "Could not open file").into()
                    }
                }
            }
            Address => self.edit(a, self.path.to_string_lossy().into()),
            New if !self.pc() => self.edit(a, tr("Nowy folder", "New folder").into()),
            Rename if !self.pc() && self.sel.len() == 1 => self.edit(a, one.unwrap().name.clone()),
            Delete if !self.pc() && one.is_some() => self.edit(a, String::new()),
            Props if one.is_some() || !self.pc() => {
                let mut paths = self.paths();
                if paths.is_empty() {
                    paths.push(self.path.clone())
                }
                self.dialog = Some(a);
                self.info = tr("Obliczanie…", "Calculating…").into();
                self.prop += 1;
                let (t, tx, g) = (
                    self.prop,
                    self.tx.clone(),
                    GENERATION.load(Ordering::Relaxed),
                );
                if self.pc() {
                    let mut free = 0;
                    let mut cap = 0;
                    self.info = if GetDiskFreeSpaceExW(
                        wide(&paths[0]).as_ptr(),
                        &mut free,
                        &mut cap,
                        null_mut(),
                    ) != 0
                    {
                        format!(
                            "{} {} {}",
                            bytes(free),
                            tr("wolne z", "free of"),
                            bytes(cap)
                        )
                    } else {
                        tr("Niedostępny", "Unavailable").into()
                    }
                } else {
                    thread::spawn(move || {
                        let size = paths.iter().try_fold(0u64, |sum, p| {
                            let m = fs::symlink_metadata(p).ok()?;
                            sum.checked_add(if m.is_dir() { total(p, g)? } else { m.len() })
                        });
                        let _ = tx.send(Event::Info(t, size));
                    });
                }
            }
            Copy | Cut | CopyPath if one.is_some() && (!self.pc() || a == CopyPath) => {
                self.note = if clip::copy(self.hwnd, &self.paths(), a == Cut, a == CopyPath) {
                    tr("Skopiowano do schowka", "Copied to clipboard").into()
                } else {
                    tr("Schowek niedostępny", "Clipboard unavailable").into()
                }
            }
            Paste if !self.pc() => {
                let (paths, cut) = clip::read(self.hwnd);
                let p = self.path.clone();
                if !paths.is_empty() {
                    self.work(move || clip::paste(paths, p, cut).map_err(|e| e.to_string()))
                }
            }
            Cancel => {
                self.dialog = None;
                self.chooser = None;
            }
            Confirm => match self.dialog.take() {
                Some(Address) => {
                    let p = PathBuf::from(self.input.trim().trim_matches('"'));
                    if p.is_absolute() || p.as_os_str().is_empty() {
                        self.go(p)
                    } else {
                        self.go(self.path.join(p))
                    }
                }
                Some(op @ (Rename | New)) => {
                    if !valid(&self.input) {
                        self.note = tr("Nieprawidłowa nazwa", "Invalid name").into();
                        return;
                    }
                    let to = self.path.join(&self.input);
                    let r = if op == New {
                        fs::create_dir(to)
                    } else {
                        rename(&one.unwrap().path, &to)
                    };
                    match r {
                        Ok(()) => self.load(),
                        Err(e) => self.note = e.to_string(),
                    }
                }
                Some(Delete) => {
                    let paths = self.paths();
                    self.work(move || trash::delete_all(paths).map_err(|e| e.to_string()))
                }
                _ => (),
            },
            Min => {
                PostMessageW(self.hwnd, WM_SYSCOMMAND, SC_MINIMIZE as _, 0);
            }
            Max => {
                PostMessageW(
                    self.hwnd,
                    WM_SYSCOMMAND,
                    if IsZoomed(self.hwnd) != 0 {
                        SC_RESTORE
                    } else {
                        SC_MAXIMIZE
                    } as _,
                    0,
                );
            }
            Close => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
            Menu => {
                self.pin_menu = None;
                self.menu = Some(self.mouse)
            }
            _ => (),
        }
    }

    fn render(&mut self, c: &mut Canvas, w: i32, h: i32) {
        c.style = self.style;
        c.glass([8, 52, 198, h - 61], 16);
        self.tab_strip(c, w);
        unsafe {
            c.icon(
                LoadIconW(GetModuleHandleW(null()), 101usize as _),
                18,
                10,
                28,
            );
        }
        c.txt([56, 0, 140, 48], "Szkło", 2, WHITE, 0);
        for (n, (s, a)) in [
            ("\u{e921}", Min),
            (
                if unsafe { IsZoomed(self.hwnd) } != 0 {
                    "\u{e923}"
                } else {
                    "\u{e922}"
                },
                Max,
            ),
            ("\u{e8bb}", Close),
        ]
        .into_iter()
        .enumerate()
        {
            let b = [w - 143 + n as i32 * 46, 6, 42, 34];
            if inside(b, c.mouse) {
                c.rect(b, MID, 9)
            }
            c.hits.push((b, a));
            c.txt(b, s, 5, WHITE, 1);
        }

        c.button(
            [15, 64, 184, 40],
            "\u{e770}",
            tr("Ten komputer", "This PC"),
            Computer,
            self.pc(),
        );
        c.txt(
            [24, 117, 166, 32],
            tr("SZYBKI DOSTĘP", "QUICK ACCESS"),
            1,
            DIM,
            0,
        );
        let count = ((h - 320) / 39).max(1) as usize;
        self.side = self.side.min(self.pins.len().saturating_sub(count));
        for (n, p) in self.pins.iter().enumerate().skip(self.side).take(count) {
            let dl = *p == self.downloads;
            let name: String = if dl {
                tr("Pobrane", "Downloads").into()
            } else {
                match label(p).as_str() {
                    "Desktop" => tr("Pulpit", "Desktop").into(),
                    "Pictures" => tr("Obrazy", "Pictures").into(),
                    "Documents" => tr("Dokumenty", "Documents").into(),
                    "Videos" => tr("Wideo", "Videos").into(),
                    "Music" => tr("Muzyka", "Music").into(),
                    s => s.into(),
                }
            };
            c.button(
                [15, 152 + (n - self.side) as i32 * 39, 184, 37],
                if dl { "\u{e896}" } else { "\u{e8b7}" },
                &name,
                Pin(n),
                *p == self.path || self.drop_on == Some(Pin(n)),
            );
        }
        c.rect([18, h - 161, 172, 1], LINE, 0);
        c.button(
            [15, h - 151, 184, 38],
            "\u{e7b3}",
            tr("Ukryte pliki", "Hidden files"),
            Hidden,
            self.hidden,
        );
        c.button(
            [15, h - 108, 184, 38],
            "\u{e9d9}",
            tr("Rozmiary folderów", "Folder sizes"),
            Sizes,
            self.sizes,
        );
        c.button(
            [15, h - 65, 184, 39],
            "\u{e713}",
            tr("Wygląd", "Appearance"),
            Settings,
            self.dialog == Some(Settings),
        );
        for (n, (icon, a)) in [
            ("\u{e72b}", Back),
            ("\u{e72a}", Forward),
            ("\u{e74a}", Up),
            ("\u{e72c}", Refresh),
        ]
        .into_iter()
        .enumerate()
        {
            c.button(
                [225 + 37 * n as i32, 61, 36, 36],
                icon,
                "",
                a,
                self.drop_on == Some(a),
            )
        }
        let path = if self.pc() {
            tr("Ten komputer", "This PC").into()
        } else {
            self.path.display().to_string()
        };
        let sw = (w / 5).clamp(150, 260);
        let sx = w - 20 - sw;
        let addr = [383, 60, sx - 393, 38];
        if self.drop_on == Some(Address) {
            c.rect(addr, DROP_FILL, 12)
        } else {
            c.glass(addr, 12)
        }
        c.txt([397, 60, addr[2] - 27, 38], &path, 0, WHITE, 0);
        c.hits.push((addr, Address));
        let sb = [sx, 60, sw, 38];
        c.glass(sb, 12);
        c.hits.push((sb, Search));
        c.txt([sx, 60, 38, 38], "\u{e721}", 3, DIM, 1);
        let hint = if self.searching {
            format!("{}│", self.query)
        } else if self.query.is_empty() {
            tr("Szukaj", "Search").into()
        } else {
            self.query.clone()
        };
        c.txt(
            [sx + 38, 60, sw - 72, 38],
            &hint,
            0,
            if self.searching || !self.query.is_empty() {
                WHITE
            } else {
                DIM
            },
            0,
        );
        if !self.query.is_empty() {
            c.button([w - 54, 63, 30, 32], "\u{e711}", "", ClearSearch, false)
        }
        if self.searching {
            c.rect([sx + 12, 96, sw - 24, 1], DIM, 1)
        }
        c.txt(
            [234, 108, w - 485, 46],
            if self.pc() {
                tr("Ten komputer", "This PC")
            } else if self.grouped() {
                tr("Pobrane", "Downloads")
            } else {
                self.path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&path)
            },
            4,
            WHITE,
            0,
        );
        if !self.pc() {
            c.button(
                [w - 237, 113, 144, 36],
                "\u{e8f4}",
                tr("Nowy folder", "New folder"),
                New,
                false,
            );
            c.button(
                [w - 92, 113, 36, 36],
                "\u{e718}",
                "",
                TogglePin,
                self.target().is_some_and(|p| self.pins.contains(&p)),
            );
        }
        c.button([w - 55, 113, 36, 36], "\u{e712}", "", Menu, false);
        let cols = [
            (233, w - 602, tr("Nazwa", "Name"), 0),
            (w - 365, 94, tr("Typ", "Type"), 3),
            (w - 267, 149, tr("Modyfikacja", "Date modified"), 1),
            (w - 115, 92, tr("Rozmiar", "Size"), 2),
        ];
        for (x, b, title, n) in cols {
            let suffix = if self.sort != n {
                ""
            } else if self.rev ^ (n == 1 || n == 2) {
                " ↓"
            } else {
                " ↑"
            };
            c.txt(
                [x, 157, b, 32],
                &format!("{title}{suffix}"),
                1,
                DIM,
                if n == 2 { 2 } else { 0 },
            );
            c.hits.push(([x, 157, b, 32], Sort(n)));
        }
        c.rect([227, 190, w - 244, 1], LINE, 0);
        self.page = ((h - 232) / 37).max(1) as usize;
        let max = self.rows.len().saturating_sub(self.page);
        self.scroll = self.scroll.min(max);
        let diff = c.shift(self.scroll, self.page, w);
        for (k, &(n, header)) in self
            .rows
            .iter()
            .skip(self.scroll)
            .take(self.page)
            .enumerate()
        {
            let y = 195 + 37 * k as i32;
            let i = &self.items[n];
            let b = [223, y, w - 238, 35];
            if !header {
                c.hits.push((b, Row(n)))
            }
            if c.reuse(k as i32, diff, self.page, b) {
                continue;
            }
            if header {
                c.txt([234, y, w - 270, 36], &group(i), 2, WHITE, 0);
                continue;
            }

            if self.drop_on == Some(Row(n)) {
                c.rect(b, DROP_FILL, 9)
            } else if self.sel.contains(&n) {
                c.rect(b, SEL, 8)
            } else if inside(b, c.mouse) {
                c.rect(b, MID, 6)
            }
            let color = if i.hidden { 0x929292 } else { WHITE };
            let drawn = match self.style.icons {
                1 => self
                    .icons
                    .as_mut()
                    .and_then(|cache| cache.get(i))
                    .is_some_and(|icon| c.icon(icon, 233, y + 6, 23)),
                2 => false,
                _ => c.embedded(
                    builtin::kind(&i.ext, i.dir, i.dir && i.path.parent().is_none()),
                    233,
                    y + 6,
                    23,
                ),
            };
            if !drawn {
                c.txt([227, y, 34, 35], glyph(i), 3, color, 1);
            }
            c.txt([267, y, w - 644, 35], &i.name, 0, color, 0);
            let kind = if self.pc() {
                tr("Dysk", "Drive").into()
            } else if i.dir {
                "Folder".into()
            } else if i.ext.is_empty() {
                tr("Plik", "File").into()
            } else {
                i.ext.to_uppercase()
            };
            c.txt([w - 365, y, 89, 35], &kind, 1, DIM, 0);
            if let Some(d) = i.date {
                c.txt(
                    [w - 267, y, 146, 35],
                    &d.format("%d.%m.%Y  %H:%M").to_string(),
                    1,
                    DIM,
                    0,
                )
            }
            if let Some(s) = i.size {
                c.txt([w - 120, y, 97, 35], &bytes(s), 1, WHITE, 2)
            }
        }
        if max > 0 {
            let track = h - 236;
            let len = (track * self.page as i32 / self.rows.len() as i32).max(24);
            let y = 195 + ((track - len) as f64 * self.scroll as f64 / max as f64) as i32;
            c.rect([w - 9, y, 4, len], DIM, 2);
            c.hits.push(([w - 15, 195, 15, track], Scroll))
        }
        if self.rows.is_empty() {
            c.txt(
                [220, 220, w - 240, 48],
                if self.loading {
                    tr("Wczytywanie…", "Loading…")
                } else if self.note.is_empty() {
                    if self.query.is_empty() {
                        tr("Ten folder jest pusty", "This folder is empty")
                    } else {
                        tr("Brak pasujących elementów", "No matching items")
                    }
                } else {
                    &self.note
                },
                0,
                DIM,
                1,
            )
        }
        c.rect([211, h - 34, w - 211, 1], LINE, 0);
        let status = if self.busy {
            tr("Trwa operacja na plikach…", "File operation in progress…").into()
        } else if !self.note.is_empty() {
            self.note.clone()
        } else {
            format!(
                "{}  {}      {}  {}",
                tr("Elementy", "Items"),
                self.indices.len(),
                tr("Zaznaczone", "Selected"),
                self.sel.len()
            )
        };
        c.txt([232, h - 34, w - 245, 34], &status, 1, DIM, 0);
        if let Some((mx, my)) = self.menu {
            c.hits.clear();
            let selected = !self.sel.is_empty();
            let mut cmds = vec![];
            if selected {
                cmds.push(("\u{e8e5}", tr("Otwórz", "Open"), Open));
                if self.sel.len() == 1 && self.target().is_none() {
                    cmds.push(("\u{e8a7}", tr("Otwórz za pomocą…", "Open with…"), OpenWith))
                }
                cmds.push((
                    "\u{e71b}",
                    tr("Kopiuj jako ścieżkę", "Copy as path"),
                    CopyPath,
                ))
            }
            if let Some(p) = self.target() {
                cmds.push((
                    "\u{e8a7}",
                    tr("Otwórz w nowej karcie", "Open in new tab"),
                    OpenTab,
                ));
                cmds.push((
                    "\u{e718}",
                    if self.pins.contains(&p) {
                        tr("Odepnij z szybkiego dostępu", "Unpin from Quick access")
                    } else {
                        tr("Przypnij do szybkiego dostępu", "Pin to Quick access")
                    },
                    TogglePin,
                ))
            }
            if !self.pc() {
                cmds.push(("\u{e8f4}", tr("Nowy folder", "New folder"), New))
            }
            cmds.push(("\u{e72c}", tr("Odśwież", "Refresh"), Refresh));
            if selected || !self.pc() {
                cmds.push(("\u{e946}", tr("Właściwości", "Properties"), Props))
            }
            let icons = selected && !self.pc();
            if !icons && !self.pc() {
                cmds.insert(0, ("\u{e77f}", tr("Wklej", "Paste"), Paste));
            }
            let icons = if let Some(n) = self.pin_menu {
                cmds = vec![
                    ("\u{e8e5}", tr("Otwórz", "Open"), Pin(n)),
                    (
                        "\u{e77a}",
                        tr("Odepnij z szybkiego dostępu", "Unpin from Quick access"),
                        Unpin(n),
                    ),
                ];
                false
            } else {
                icons
            };
            let height = cmds.len() as i32 * 39 + 18 + if icons { 51 } else { 0 };
            let x = mx.clamp(6, w - 300);
            let mut y = my.clamp(6, h - height - 6);
            c.rect([x - 1, y - 1, 294, height + 2], SEL, 11);
            c.rect([x, y, 292, height], 0x212121, 10);
            y += 9;
            if icons {
                for (n, (icon, a)) in [
                    ("\u{e8c6}", Cut),
                    ("\u{e8c8}", Copy),
                    ("\u{e77f}", Paste),
                    ("\u{e8ac}", Rename),
                    ("\u{e74d}", Delete),
                ]
                .into_iter()
                .enumerate()
                {
                    c.button([x + 10 + n as i32 * 55, y, 49, 38], icon, "", a, false)
                }
                c.rect([x + 10, y + 44, 272, 1], SEL, 0);
                y += 51
            }
            for (icon, name, a) in cmds {
                c.button([x + 7, y, 278, 38], icon, name, a, false);
                y += 39
            }
        }
        if let Some(a) = self.dialog {
            c.hits.clear();
            if a == OpenWith {
                if let Some(p) = &self.chooser {
                    p.draw(c, w, h)
                }
                return;
            }
            if a == Settings {
                self.settings(c, w, h);
                return;
            }
            let props = a == Props;
            let height = if props { 330 } else { 194 };
            let x = w / 2 - 268;
            let y = (h - height) / 2;
            c.rect([x - 1, y - 1, 538, height + 2], SEL, 14);
            c.rect([x, y, 536, height], 0x222222, 13);
            c.txt(
                [x + 24, y + 12, 480, 48],
                match a {
                    Props => tr("Właściwości", "Properties"),
                    Delete => tr("Przenieść do Kosza?", "Move to Recycle Bin?"),
                    Rename => tr("Zmień nazwę", "Rename"),
                    New => tr("Nowy folder", "New folder"),
                    _ => tr("Przejdź do folderu", "Go to folder"),
                },
                4,
                WHITE,
                0,
            );
            if props {
                let one = self.sel.first().map(|&n| &self.items[n]);
                let name = if self.sel.len() > 1 {
                    format!(
                        "{}  {}",
                        tr("Zaznaczone elementy", "Selected items"),
                        self.sel.len()
                    )
                } else {
                    one.map(|i| i.name.clone())
                        .unwrap_or_else(|| label(&self.path))
                };
                let mut fields = vec![
                    (tr("Nazwa", "Name"), name),
                    (tr("Lokalizacja", "Location"), path),
                    (tr("Rozmiar", "Size"), self.info.clone()),
                ];
                if self.sel.len() <= 1 {
                    let p = one.map(|i| &i.path).unwrap_or(&self.path);
                    if let Ok(m) = fs::symlink_metadata(p) {
                        fields.push((
                            tr("Rodzaj", "Type"),
                            if m.is_dir() {
                                "Folder".into()
                            } else {
                                format!(
                                    "{} {}",
                                    tr("Plik", "File"),
                                    label(p).split('.').next_back().unwrap_or("").to_uppercase()
                                )
                            },
                        ));
                        for (key, t) in [
                            (tr("Utworzono", "Created"), m.created()),
                            (tr("Zmieniono", "Modified"), m.modified()),
                        ] {
                            if let Ok(t) = t {
                                fields.push((
                                    key,
                                    chrono::DateTime::<chrono::Local>::from(t)
                                        .format("%d.%m.%Y  %H:%M:%S")
                                        .to_string(),
                                ))
                            }
                        }
                    }
                }
                for (k, (key, val)) in fields.iter().enumerate() {
                    let top = y + 64 + 32 * k as i32;
                    c.txt([x + 24, top, 115, 31], key, 1, DIM, 0);
                    c.txt([x + 140, top, 371, 31], val, 0, WHITE, 0)
                }
            } else if a == Delete {
                c.txt(
                    [x + 24, y + 67, 488, 40],
                    &format!(
                        "{}  {}",
                        tr("Liczba zaznaczonych elementów", "Selected items"),
                        self.sel.len()
                    ),
                    0,
                    WHITE,
                    0,
                )
            } else {
                c.rect(
                    [x + 23, y + 66, 490, 40],
                    if self.replace { SEL } else { 0x151515 },
                    6,
                );
                let start = self.input[..self.cursor]
                    .char_indices()
                    .rev()
                    .nth(47)
                    .map_or(0, |(n, _)| n);
                let s = format!(
                    "{}│{}",
                    &self.input[start..self.cursor],
                    &self.input[self.cursor..]
                );
                c.txt(
                    [x + 33, y + 66, 470, 40],
                    &s,
                    0,
                    WHITE,
                    if s.len() > 56 { 2 } else { 0 },
                )
            }
            let top = y + height - 56;
            if !props {
                c.button(
                    [x + 270, top, 112, 36],
                    "\u{e711}",
                    tr("Anuluj", "Cancel"),
                    Cancel,
                    false,
                )
            }
            c.button(
                [x + 389, top, 124, 36],
                "\u{e73e}",
                if a == Delete {
                    tr("Do Kosza", "Recycle")
                } else {
                    "OK"
                },
                Confirm,
                true,
            );
        }
    }

    unsafe fn key(&mut self, k: u32) {
        if let Some(p) = &self.chooser {
            let action = match k {
                27 => Cancel,
                33 => AppPage(false),
                34 => AppPage(true),
                38 => AppStep(false),
                40 | 9 => AppStep(true),
                13 => p.current(),
                _ => return,
            };
            self.act(action);
            return;
        }
        if self.dialog.is_none() && !self.searching && down(17) && down(16) && k == 79 {
            self.act(OpenWith);
            return;
        }

        let ctrl = down(17);
        let shift = down(16);
        if self.dialog.is_none()
            && self.menu.is_none()
            && k == 27
            && (self.searching || !self.query.is_empty())
        {
            self.act(ClearSearch);
            return;
        }
        if k == 27 {
            if self.dialog.take().is_some() || self.menu.take().is_some() {
                return;
            }
            self.dialog = None;
            self.chooser = None;
            self.menu = None;
            self.sel.clear();
            return;
        }
        if let Some(a) = self.dialog {
            if k == 13 {
                self.act(Confirm);
                return;
            }
            if matches!(a, New | Rename | Address) {
                let prev = self.input[..self.cursor]
                    .char_indices()
                    .next_back()
                    .map_or(0, |(n, _)| n);
                let next = self.cursor
                    + self.input[self.cursor..]
                        .chars()
                        .next()
                        .map_or(0, char::len_utf8);
                match (ctrl, k) {
                    (true, 65) => {
                        self.replace = true;
                        self.cursor = self.input.len()
                    }
                    (true, 67 | 88) => {
                        if clip::copy(self.hwnd, &[PathBuf::from(&self.input)], false, true)
                            && k == 88
                        {
                            self.input.clear();
                            self.cursor = 0;
                            self.replace = false
                        }
                    }
                    (true, 86) => {
                        let s = clip::string(self.hwnd);
                        if !s.is_empty() {
                            self.insert(s.trim())
                        }
                    }
                    (_, 8 | 46) if self.replace => self.insert(""),
                    (_, 8) => {
                        self.input.drain(prev..self.cursor);
                        self.cursor = prev
                    }
                    (_, 46) => {
                        self.input.drain(self.cursor..next);
                    }
                    (_, 37 | 39 | 35 | 36) => {
                        self.cursor = match k {
                            36 => 0,
                            35 => self.input.len(),
                            37 if self.replace => 0,
                            37 => prev,
                            _ => next,
                        };
                        self.replace = false
                    }
                    _ => (),
                }
            }
            return;
        }
        if ctrl {
            match k {
                84 => {
                    self.act(NewTab);
                    return;
                }
                87 => {
                    self.act(CloseTab(self.active));
                    return;
                }
                9 => {
                    self.cycle(shift);
                    return;
                }
                49..=57 => {
                    self.switch(if k == 57 {
                        self.tabs.len() - 1
                    } else {
                        k as usize - 49
                    });
                    return;
                }
                _ => (),
            }
        }
        if self.searching {
            match (ctrl, k) {
                (_, 8) => {
                    self.query.pop();
                    self.filter()
                }
                (_, 13 | 40) => {
                    self.searching = false;
                    if let Some(&v) = self.indices.first() {
                        self.select(v, false, false)
                    }
                }
                (true, 86) => {
                    self.query.push_str(clip::string(self.hwnd).trim());
                    self.filter()
                }
                (true, 65) => {
                    self.query.clear();
                    self.filter()
                }
                (true, 76) => {
                    self.searching = false;
                    self.act(Address)
                }
                _ => (),
            }
            return;
        }
        let n = self.indices.binary_search(&self.focus).unwrap_or(0);
        let a = match (ctrl, k) {
            (true, 70) => Search,
            (true, 188) => Settings,
            (true, 65) => All,
            (true, 67) => {
                if shift {
                    CopyPath
                } else {
                    Copy
                }
            }
            (true, 88) => Cut,
            (true, 86) => Paste,
            (true, 72) => Hidden,
            (true, 76) => Address,
            (true, 78) if shift => New,
            (_, 113) => Rename,
            (_, 116) => Refresh,
            (_, 46) => Delete,
            (_, 8) => Back,
            (_, 13) => {
                if down(18) {
                    Props
                } else {
                    Open
                }
            }
            (_, 37) => Back,
            (_, 39) => Forward,
            (_, 38) if down(18) => Up,
            (_, 38 | 40 | 36 | 35 | 33 | 34) => {
                let next = match k {
                    38 => n.saturating_sub(1),
                    40 if self.sel.is_empty() => 0,
                    40 => n + 1,
                    36 => 0,
                    35 => self.indices.len(),
                    33 => n.saturating_sub(self.page),
                    _ => n + self.page,
                };
                if let Some(&v) = self
                    .indices
                    .get(next.min(self.indices.len().saturating_sub(1)))
                {
                    self.select(v, false, shift)
                }
                return;
            }
            (_, 93) => Menu,
            _ => return,
        };
        self.act(a)
    }
    fn insert(&mut self, s: &str) {
        if self.replace {
            self.input.clear();
            self.replace = false
        }
        if self.input.is_empty() {
            self.cursor = 0
        }
        self.input.insert_str(self.cursor, s);
        self.cursor += s.len()
    }
    unsafe fn click(&mut self, m: u32) {
        let a = self
            .hits
            .iter()
            .rev()
            .find(|(b, _)| inside(*b, self.mouse))
            .map(|(_, a)| *a)
            .unwrap_or(Empty);
        if a != Search {
            self.searching = false
        }
        if self.menu.take().is_some() || self.dialog.is_some() {
            if m == WM_LBUTTONDOWN {
                self.act(a)
            }
            return;
        }
        if m == WM_MBUTTONDOWN {
            match a {
                Computer => self.add_tab(PathBuf::new()),
                Tab(n) | CloseTab(n) => self.close_tab(n),
                Row(n) if self.items.get(n).is_some_and(|i| i.dir) => {
                    self.add_tab(self.items[n].path.clone())
                }
                Pin(n) => {
                    if let Some(p) = self.pins.get(n) {
                        self.add_tab(p.clone())
                    }
                }
                _ => (),
            }
            return;
        }
        if m == WM_RBUTTONDOWN {
            self.pin_menu = None;
            match a {
                Row(n) => {
                    if !self.sel.contains(&n) {
                        self.select(n, false, false)
                    }
                }
                Pin(n) => {
                    if n >= self.pins.len() {
                        return;
                    }
                    self.pin_menu = Some(n);
                }
                _ => self.sel.clear(),
            }
            self.menu = Some(self.mouse);
            return;
        }
        match a {
            Row(n) => {
                if m == WM_LBUTTONDBLCLK {
                    self.select(n, false, false);
                    self.act(Open)
                } else {
                    let keep = self.sel.contains(&n) && !down(17) && !down(16);
                    if !keep {
                        self.select(n, down(17), down(16))
                    }
                    if self.sel.contains(&n) && !self.pc() {
                        self.press = Some((self.mouse, n, keep));
                        SetCapture(self.hwnd);
                    }
                }
            }
            Scroll => {
                self.drag = true;
                SetCapture(self.hwnd);
                self.slide()
            }
            Empty => self.sel.clear(),
            _ => {
                if m == WM_LBUTTONDOWN {
                    self.act(a)
                }
            }
        }
    }
    fn slide(&mut self) {
        if let Some((b, _)) = self.hits.iter().find(|(_, a)| *a == Scroll) {
            self.scroll = (((self.mouse.1 - b[1]) as f64 / b[3] as f64).clamp(0., 1.)
                * self.rows.len() as f64) as usize;
            self.scroll = self.scroll.saturating_sub(self.page / 2)
        }
    }
}
fn watch(dir: &Path, g: usize, tx: Wake) {
    unsafe {
        let handle = FindFirstChangeNotificationW(
            wide(dir).as_ptr(),
            0,
            FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_DIR_NAME
                | FILE_NOTIFY_CHANGE_LAST_WRITE
                | FILE_NOTIFY_CHANGE_ATTRIBUTES,
        );
        if handle == INVALID_HANDLE_VALUE {
            return;
        }
        while !cancelled(g) {
            match windows_sys::Win32::System::Threading::WaitForSingleObject(handle, 750) {
                WAIT_TIMEOUT => continue,
                WAIT_OBJECT_0 => {
                    if FindNextChangeNotification(handle) == 0
                        || tx.send(Event::Changed(g)).is_err()
                    {
                        break;
                    }
                    thread::sleep(std::time::Duration::from_millis(100))
                }
                _ => break,
            }
        }
        FindCloseChangeNotification(handle);
    }
}
unsafe fn down(k: i32) -> bool {
    GetKeyState(k) < 0
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
unsafe extern "system" fn procwin(hwnd: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_NCCALCSIZE => return 0,
        WM_GETMINMAXINFO => {
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                let mm = &mut *(l as *mut MINMAXINFO);
                let area = mi.rcWork;
                mm.ptMaxPosition = POINT {
                    x: area.left - mi.rcMonitor.left,
                    y: area.top - mi.rcMonitor.top,
                };
                mm.ptMaxSize = POINT {
                    x: area.right - area.left,
                    y: area.bottom - area.top,
                };
            }
            let s = GetDpiForWindow(hwnd) as i32;
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: 810 * s / 96,
                y: 510 * s / 96,
            };
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_DESTROY => {
            drag::revoke(hwnd);
            PostQuitMessage(0);
            return 0;
        }
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER,
            );
            return 0;
        }
        _ => (),
    }
    let mut launch = None;
    let result = APP.with(|cell| {
        let mut borrow = cell.try_borrow_mut().ok()?;
        let a = borrow.as_mut()?;
        let s = GetDpiForWindow(hwnd) as f32 / 96.;
        a.scale = s;
        let mut r: RECT = zeroed();
        GetClientRect(hwnd, &mut r);
        let width = (r.right as f32 / s) as i32;
        let height = (r.bottom as f32 / s) as i32;
        let mut partial = false;
        let mut p = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        if m == WM_NCHITTEST {
            ScreenToClient(hwnd, &mut p);
        }
        let (x, y) = ((p.x as f32 / s) as i32, (p.y as f32 / s) as i32);
        match m {
            WM_NCHITTEST => {
                if IsZoomed(hwnd) == 0 {
                    let hit = match (x < 6, x >= width - 6, y < 6, y >= height - 6) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, _, _, _) => HTLEFT,
                        (_, true, _, _) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => 0,
                    };
                    if hit != 0 {
                        return Some(hit as isize);
                    }
                }
                return Some(if y < 48
                    && x < width - 144
                    && !a.hits.iter().any(|(b, _)| inside(*b, (x, y)))
                {
                    HTCAPTION
                } else {
                    HTCLIENT
                } as isize);
            }
            WM_PRINTCLIENT | WM_PAINT => {
                let printing = m == WM_PRINTCLIENT;
                let mut ps = zeroed();
                let dc = if printing {
                    w as HDC
                } else {
                    BeginPaint(hwnd, &mut ps)
                };
                if width >= 600 && height >= 380 {
                    if !a
                        .canvas
                        .as_ref()
                        .is_some_and(|c| c.fits(r.right, r.bottom, s))
                    {
                        a.canvas = Canvas::new(dc, r.right, r.bottom, s, a.mouse);
                        a.dirty = 2;
                    }
                    if let Some(mut c) = a.canvas.take() {
                        let list = a.dirty == 1;
                        if a.dirty != 0 {
                            c.begin(list, a.mouse);
                            a.render(&mut c, width, height);
                            c.update(a.blur, list);
                            std::mem::swap(&mut a.hits, &mut c.hits);
                            a.dirty = 0;
                        }
                        c.show(dc, list && !printing);
                        // DWM retains the presented image. Keep our scroll buffer only during activity.
                        SetTimer(hwnd, 3, 550, None);
                        a.canvas = Some(c);
                    }
                }
                if !printing {
                    EndPaint(hwnd, &ps);
                }
                return Some(0);
            }
            WM_TIMER if w == 3 => {
                KillTimer(hwnd, 3);
                a.canvas = None;
                return Some(0);
            }
            WM_SIZE if w == SIZE_MINIMIZED as usize => {
                KillTimer(hwnd, 3);
                a.canvas = None;
                return Some(0);
            }
            WM_TIMER if w == 2 => {
                if a.dragging
                    || a.drop_on.is_some()
                    || a.press.is_some()
                    || a.dialog.is_some()
                    || a.menu.is_some()
                    || a.busy
                    || a.loading
                    || a.drag
                {
                    return Some(0);
                }
                a.refresh()
            }
            WM_APP => {
                if !a.poll() {
                    return Some(0);
                }
            }
            WM_MOUSEMOVE => {
                if let Some(((px, py), _, _)) = a.press {
                    if w & 1 != 0 && ((x - px).abs() >= 5 || (y - py).abs() >= 5) {
                        a.press = None;
                        ReleaseCapture();
                        a.dragging = true;
                        launch = Some(a.paths());
                        return Some(0);
                    }
                }
                let old = a.mouse;
                a.mouse = (x, y);
                partial = a.menu.is_none()
                    && a.dialog.is_none()
                    && old.0 >= 220
                    && x >= 220
                    && old.1 >= 195
                    && y >= 195;
                if a.slider.is_some() {
                    a.adjust();
                    partial = false
                } else if a.drag {
                    partial = true;
                    a.slide()
                } else if !a
                    .hits
                    .iter()
                    .any(|(b, _)| inside(*b, old) != inside(*b, a.mouse))
                {
                    return Some(0);
                }
            }
            WM_LBUTTONUP => {
                if let Some((_, n, keep)) = a.press.take() {
                    ReleaseCapture();
                    if keep {
                        a.select(n, false, false);
                        a.dirty = 2;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return Some(0);
                }
                if !a.drag && a.slider.is_none() {
                    return Some(0);
                }
                if a.slider.take().is_some() {
                    a.save()
                }
                a.drag = false;
                ReleaseCapture();
            }
            WM_CAPTURECHANGED => {
                a.press = None;
                a.slider = None;
                a.drag = false
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                a.mouse = (x, y);
                a.click(m)
            }
            WM_MOUSEWHEEL if a.chooser.is_some() => a.act(AppPage(((w >> 16) as i16) < 0)),
            WM_MOUSEWHEEL if a.dialog.is_none() => {
                a.wheel -= (w >> 16) as i16 as isize;
                let delta = a.wheel / 40;
                a.wheel %= 40;
                if delta == 0 {
                    return Some(0);
                }
                if a.menu.take().is_some() {
                    a.dirty = 2;
                    InvalidateRect(hwnd, null(), 0);
                    return Some(0);
                }
                if a.mouse.1 < 48 && a.mouse.1 >= 0 && a.tabs.len() > 1 {
                    a.cycle(delta < 0)
                } else if a.mouse.0 < 210 {
                    a.side = a.side.saturating_add_signed(delta)
                } else {
                    let next = a
                        .scroll
                        .saturating_add_signed(delta)
                        .min(a.rows.len().saturating_sub(a.page));
                    if next == a.scroll {
                        return Some(0);
                    }
                    a.scroll = next;
                    partial = a.hits.iter().any(|(_, a)| *a == Computer);
                }
            }
            WM_XBUTTONDOWN if a.dialog.is_none() => {
                a.act(if w >> 16 == 1 { Back } else { Forward })
            }
            WM_KEYDOWN => a.key(w as _),
            WM_SYSKEYDOWN if matches!(w, 13 | 37 | 38 | 39) => a.key(w as _),
            WM_CHAR if w >= 32 && !down(17) && a.searching && a.dialog.is_none() => {
                if let Some(ch) = char::from_u32(w as _) {
                    a.query.push(ch);
                    a.filter()
                }
            }
            WM_CHAR if w >= 32 && !down(17) && matches!(a.dialog, Some(Rename | Address | New)) => {
                if let Some(ch) = char::from_u32(w as _) {
                    a.insert(&ch.to_string())
                }
            }
            WM_CLOSE if a.busy => {
                a.note = tr(
                    "Poczekaj na zakończenie operacji",
                    "Wait for the file operation to finish",
                )
                .into()
            }
            WM_SIZE => (),
            _ => return None,
        }
        a.dirty = a.dirty.max(if partial { 1 } else { 2 });
        InvalidateRect(hwnd, null(), 0);
        Some(0)
    });
    if let Some(paths) = launch {
        let result = drag::start(hwnd, &paths);
        APP.with(|cell| {
            if let Some(a) = cell.borrow_mut().as_mut() {
                a.dragging = false;
                a.drop_on = None;
                a.dirty = 2;
                if result.is_err() {
                    a.note = tr("Nie udało się przeciągnąć plików", "Could not drag files").into()
                }
                InvalidateRect(hwnd, null(), 0);
            }
        });
    }
    result.unwrap_or_else(|| DefWindowProcW(hwnd, m, w, l))
}
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--icon-worker")) {
        icons::worker();
        return;
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        windows_sys::Win32::System::Ole::OleInitialize(null());
        let name = wide("SzkloExplorer");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(procwin),
            hInstance: instance,
            hIcon: LoadIconW(instance, 101usize as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let dpi = GetDpiForSystem() as i32;
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            wide("Szkło").as_ptr(),
            WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            ((GetSystemMetrics(SM_CXSCREEN) - 1140 * dpi / 96) / 2).max(0),
            ((GetSystemMetrics(SM_CYSCREEN) - 740 * dpi / 96) / 2).max(0),
            (1140 * dpi / 96).min(GetSystemMetrics(SM_CXSCREEN)),
            (740 * dpi / 96).min(GetSystemMetrics(SM_CYSCREEN)),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        DwmSetWindowAttribute(hwnd, 20, &1i32 as *const _ as _, 4);
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        DwmExtendFrameIntoClientArea(hwnd, &margins);
        DwmSetWindowAttribute(hwnd, 34, &0xfffffffeu32 as *const _ as _, 4);
        DwmSetWindowAttribute(hwnd, 33, &2i32 as *const _ as _, 4);
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        APP.with(|cell| *cell.borrow_mut() = Some(App::new(hwnd, true)));
        if drag::register(hwnd).is_err() {
            APP.with(|cell| {
                cell.borrow_mut().as_mut().unwrap().note =
                    tr("Przeciąganie niedostępne", "Drag and drop unavailable").into()
            })
        }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        windows_sys::Win32::System::Ole::OleUninitialize();
    }
}
#[cfg(test)]
mod tests;

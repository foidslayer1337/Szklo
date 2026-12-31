//! Window state and everything the user can do.
use super::*;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Language(bool),
    IconMode(u8),
    Accent(u8),
    Tab(usize),
    CloseTab(usize),
    NewTab,
    OpenTab,
    PrevTab,
    NextTab,
    Reopen,
    Window,
    Settings,
    Material(u8),
    Slider(usize),
    ResetStyle,
    Search,
    Deep,
    ClearSearch,
    Caret,
    Back,
    Forward,
    Up,
    Refresh,
    Address,
    Crumb(usize),
    Computer,
    Bin,
    Drive(usize),
    Pin(usize),
    Unpin(usize),
    TogglePin,
    Row(usize),
    Sort(usize),
    View(u8),
    Pane,
    Hidden,
    Sizes,
    New,
    NewFile,
    Min,
    Max,
    Close,
    Open,
    Reveal,
    Peek,
    PeekStep(bool),
    RunAs,
    OpenWith,
    UseApp(usize),
    BrowseApp,
    AppStep(bool),
    AppPage(bool),
    Copy,
    Cut,
    Paste,
    Duplicate,
    Delete,
    Erase,
    Rename,
    Props,
    Sheet,
    CopyPath,
    Shortcut,
    Zip,
    Unzip,
    Terminal,
    Native,
    Restore,
    EmptyBin,
    Undo,
    Redo,
    All,
    Invert,
    Stop,
    Dismiss,
    Cancel,
    Confirm,
    Menu,
    NewMenu,
    ViewMenu,
    /// Belongs to the interface but does nothing.
    Idle,
    Empty,
    Scroll,
}
pub enum Event {
    Apps(u64, Vec<String>),
    Note(String),
    Thumb(thumbs::Key, Option<Bitmap>),
    Changed(usize),
    List(usize, std::io::Result<Vec<Item>>),
    Found(usize, Vec<Item>),
    FoundAll(usize),
    Size(usize, u32, Option<u64>),
    SizesDone(usize),
    Progress(u32),
    Done(Box<Finish>),
    Info(u64, Option<u64>),
    Peeked(peek::Info),
    Drives(Vec<Item>),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    Run,
    Undo,
    Redo,
}
pub struct Finish {
    done: ops::Done,
    way: Way,
    error: Option<String>,
}
#[derive(Clone)]
pub struct Wake(pub Sender<Event>, pub usize);
impl Wake {
    pub fn send(&self, event: Event) -> Result<(), SendError<Event>> {
        self.0.send(event)?;
        unsafe {
            PostMessageW(self.1 as HWND, WM_APP, 0, 0);
        }
        Ok(())
    }
}
/// Work that runs a message loop of its own, so it must wait until the state is released.
pub enum After {
    Drag(Vec<PathBuf>),
    Native(Vec<PathBuf>, PathBuf),
    Browse(PathBuf),
}
/// A value gliding to its goal.
#[derive(Default)]
pub struct Glide {
    pub v: f32,
    pub to: f32,
}
impl Glide {
    pub fn at(v: f32) -> Self {
        Self { v, to: v }
    }
    pub fn snap(&mut self, v: f32) {
        *self = Self::at(v)
    }
    pub fn step(&mut self, dt: f32, rate: f32, near: f32) -> bool {
        if self.v == self.to {
            return false;
        }
        self.v += (self.to - self.v) * (1. - (-dt * rate).exp());
        if (self.to - self.v).abs() < near {
            self.v = self.to
        }
        true
    }
}
pub struct App {
    pub hwnd: HWND,
    pub tx: Wake,
    pub rx: Receiver<Event>,
    // Window and frame
    pub canvas: Option<Canvas>,
    pub text: Option<std::rc::Rc<RefCell<Text>>>,
    pub dirty: bool,
    pub damage: Vec<Box4>,
    pub size: (i32, i32),
    pub hits: Vec<(Box4, Act)>,
    pub mouse: (i32, i32),
    pub scale: f32,
    pub blur: bool,
    pub style: Style,
    pub smooth: bool,
    pub after: Option<After>,
    pub thumbs: Thumbs,
    // Tabs and places
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub first: usize,
    pub closed: Vec<PathBuf>,
    pub tab_x: Glide,
    pub path: PathBuf,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    pub downloads: PathBuf,
    pub pins: Vec<PathBuf>,
    pub drives: Vec<Item>,
    pub config: PathBuf,
    pub session: bool,
    // Listing
    pub items: Vec<Item>,
    pub indices: Vec<usize>,
    pub version: u64,
    pub plan: Plan,
    pub sel: BTreeSet<usize>,
    pub focus: usize,
    pub anchor: usize,
    pub restore: Option<(f32, BTreeSet<PathBuf>)>,
    pub pick: Option<(Vec<PathBuf>, bool)>,
    pub loading: Option<Instant>,
    pub fresh: bool,
    pub watcher: Option<Watcher>,
    pub hidden: bool,
    pub sizes: bool,
    pub sort: usize,
    pub rev: bool,
    pub view: u8,
    pub pane: bool,
    pub scroll: Glide,
    pub enter: Glide,
    pub side: i32,
    // Search
    pub query: String,
    pub deep: bool,
    pub found: bool,
    // Pointer
    pub drop_on: Option<Act>,
    pub press: Option<((i32, i32), usize, bool)>,
    pub dragging: bool,
    pub drag: bool,
    pub marking: bool,
    pub band: Option<((i32, i32), BTreeSet<usize>)>,
    pub slider: Option<usize>,
    pub typed: (String, Instant),
    // Sheets
    pub mode: Option<Act>,
    pub field: Field,
    pub menu: Option<Popup>,
    pub dialog: Option<Act>,
    pub pop: Glide,
    pub chooser: Option<open_with::Chooser>,
    pub recent_apps: std::collections::BTreeMap<std::ffi::OsString, PathBuf>,
    pub facts: Vec<(&'static str, String)>,
    pub prop: u64,
    pub info: peek::Info,
    pub info_wait: PathBuf,
    // Operations
    pub note: String,
    pub offer: bool,
    pub busy: bool,
    pub percent: u32,
    pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub undo: Vec<ops::Done>,
    pub redo: Vec<ops::Done>,
    pub cut: BTreeSet<PathBuf>,
    pub bar: Box4,
    pub bar_w: Glide,
}
/// The Shell passes a drive as `"C:\\"`, where the backslash swallows the closing quote.
pub fn argument(p: &std::ffi::OsStr) -> PathBuf {
    let text = p.to_string_lossy();
    match text.strip_suffix('"') {
        Some(drive) => format!("{drive}\\").into(),
        None => p.into(),
    }
}
impl App {
    pub unsafe fn new(hwnd: HWND, blur: bool) -> Self {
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
        let (mut hidden, mut sizes, mut pane, mut view) = (false, false, false, 0);
        if let Ok(data) = fs::read_to_string(&config) {
            let mut lines = data.lines();
            if let Some(line) = lines.next() {
                let parts: Vec<&str> = line.split('|').collect();
                EN.store(parts.contains(&"en"), Ordering::Relaxed);
                style = Style::parse(line);
                hidden = parts[0].contains('h');
                sizes = parts[0].contains('s');
                pane = parts[0].contains('p');
                view = parts
                    .get(8)
                    .and_then(|v| v.parse().ok())
                    .filter(|v| *v < 4)
                    .unwrap_or(0);
                pins = lines.filter(|s| !s.is_empty()).map(PathBuf::from).collect()
            }
        }
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let extra = args.first().is_some_and(|a| a == "--new");
        let path = args
            .get(extra as usize)
            .map(|p| argument(p))
            .and_then(|p| std::path::absolute(p).ok())
            .filter(|p| p.is_dir())
            .unwrap_or_default();
        let tx = Wake(tx, hwnd as usize);
        let mut on = 0i32;
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut _ as _, 0);
        let mut a = Self {
            hwnd,
            thumbs: Thumbs::new(tx.clone()),
            tx,
            rx,
            canvas: None,
            text: None,
            dirty: true,
            damage: vec![],
            size: (1180, 760),
            hits: vec![],
            mouse: (-1, -1),
            scale: GetDpiForWindow(hwnd).max(96) as f32 / 96.,
            blur,
            style,
            smooth: on != 0 && !hwnd.is_null(),
            after: None,
            tabs: vec![TabState::default()],
            active: 0,
            first: 0,
            closed: vec![],
            tab_x: Glide::at(-1.),
            path,
            back: vec![],
            forward: vec![],
            downloads,
            pins,
            drives: vec![],
            config,
            session: args.is_empty() && !hwnd.is_null(),
            items: vec![],
            indices: vec![],
            version: 1,
            plan: Plan::default(),
            sel: BTreeSet::new(),
            focus: 0,
            anchor: 0,
            restore: None,
            pick: None,
            loading: None,
            fresh: true,
            watcher: None,
            hidden,
            sizes,
            sort: 0,
            rev: false,
            view,
            pane,
            scroll: Glide::default(),
            enter: Glide::at(1.),
            side: 0,
            query: String::new(),
            deep: false,
            found: false,
            drop_on: None,
            press: None,
            dragging: false,
            drag: false,
            marking: false,
            band: None,
            slider: None,
            typed: (String::new(), Instant::now()),
            mode: None,
            field: Field::default(),
            menu: None,
            dialog: None,
            pop: Glide::at(1.),
            chooser: None,
            recent_apps: Default::default(),
            facts: vec![],
            prop: 0,
            info: Default::default(),
            info_wait: PathBuf::new(),
            note: String::new(),
            offer: false,
            busy: false,
            percent: 0,
            stop: Default::default(),
            undo: vec![],
            redo: vec![],
            cut: BTreeSet::new(),
            bar: [0; 4],
            bar_w: Glide::default(),
        };
        a.apply_style();
        if a.session {
            a.resume()
        }
        a.sort = usize::from(a.grouped());
        a.find_drives();
        a.load(true);
        a
    }
    fn session_file(&self) -> PathBuf {
        self.config.with_file_name("sesja.txt")
    }
    /// Reopen the tabs and the window position of the last time.
    unsafe fn resume(&mut self) {
        let Ok(data) = fs::read_to_string(self.session_file()) else {
            return;
        };
        let mut lines = data.lines();
        let place: Vec<i32> = lines
            .next()
            .unwrap_or("")
            .split(' ')
            .filter_map(|v| v.parse().ok())
            .collect();
        if let [left, top, right, bottom, big] = place[..] {
            let area = RECT {
                left,
                top,
                right,
                bottom,
            };
            if right - left > 300
                && bottom - top > 200
                && !MonitorFromRect(&area, MONITOR_DEFAULTTONULL).is_null()
            {
                let mut p: WINDOWPLACEMENT = zeroed();
                p.length = size_of::<WINDOWPLACEMENT>() as u32;
                p.showCmd = SW_HIDE as u32;
                p.rcNormalPosition = area;
                if big == 1 {
                    p.flags = WPF_RESTORETOMAXIMIZED;
                }
                SetWindowPlacement(self.hwnd, &p);
                if big == 1 {
                    PostMessageW(self.hwnd, WM_SYSCOMMAND, SC_MAXIMIZE as _, 0);
                }
            }
        }
        let mut tabs = vec![];
        let mut active = 0;
        for line in lines.take(40) {
            let Some((mark, path)) = line.split_at_checked(1) else {
                continue;
            };
            // A network folder that is gone would block the start.
            let path = PathBuf::from(path);
            let local = !path.as_os_str().as_encoded_bytes().starts_with(b"\\\\");
            if !path.as_os_str().is_empty() && path != Path::new(BIN) && local && !path.is_dir() {
                continue;
            }
            if mark == "*" {
                active = tabs.len()
            }
            tabs.push(TabState::open(path, &self.downloads))
        }
        if !tabs.is_empty() {
            self.path = tabs[active].path.clone();
            self.tabs = tabs;
            self.active = active
        }
    }
    pub unsafe fn remember(&self) {
        if !self.session {
            return;
        }
        let mut p: WINDOWPLACEMENT = zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as u32;
        GetWindowPlacement(self.hwnd, &mut p);
        let r = p.rcNormalPosition;
        let big = IsZoomed(self.hwnd) != 0
            || IsIconic(self.hwnd) != 0 && p.flags & WPF_RESTORETOMAXIMIZED != 0;
        let mut s = format!(
            "{} {} {} {} {}\n",
            r.left, r.top, r.right, r.bottom, big as u8
        );
        for n in 0..self.tabs.len() {
            s.push(if n == self.active { '*' } else { ' ' });
            s.push_str(&self.tab_path(n).to_string_lossy());
            s.push('\n')
        }
        let _ = fs::write(self.session_file(), s);
    }
    pub fn save(&mut self) {
        let flag = |on: bool, s: &'static str| if on { s } else { "" };
        let mut s = format!(
            "{}{}{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
            flag(self.hidden, "h"),
            flag(self.sizes, "s"),
            flag(self.pane, "p"),
            self.style.mode,
            self.style.shade,
            self.style.shine,
            self.style.icons,
            tr("pl", "en"),
            self.style.bend,
            self.style.accent,
            self.view,
        );
        for p in &self.pins {
            s.push_str(&p.to_string_lossy());
            s.push('\n')
        }
        // Written next to the old file first, so a crash never leaves half a file.
        let temp = self.config.with_extension("tmp");
        if fs::create_dir_all(self.config.parent().unwrap())
            .and_then(|_| fs::write(&temp, s))
            .and_then(|_| fs::rename(&temp, &self.config))
            .is_err()
        {
            self.note = tr("Nie udało się zapisać ustawień", "Could not save settings").into()
        }
    }
    pub fn pc(&self) -> bool {
        self.path.as_os_str().is_empty()
    }
    pub fn bin(&self) -> bool {
        self.path == Path::new(BIN)
    }
    /// A folder on a disk, where files can be changed.
    pub fn real(&self) -> bool {
        !self.pc() && !self.bin()
    }
    pub fn grouped(&self) -> bool {
        self.path == self.downloads && !self.found
    }
    fn order(&self) -> Order {
        Order {
            by: self.sort,
            rev: self.rev,
            days: self.grouped(),
        }
    }
    pub fn touch(&mut self, b: Box4) {
        self.damage.push(b)
    }
    fn leave(&mut self) {
        self.mode = None;
        self.query.clear();
        self.found = false;
        self.menu = None;
        self.dialog = None;
        self.chooser = None;
        self.note.clear();
        self.offer = false
    }
    pub fn go(&mut self, p: PathBuf) {
        self.leave();
        if self.path != p {
            self.forward.clear();
            self.back.push(std::mem::replace(&mut self.path, p));
            if self.back.len() > 200 {
                self.back.remove(0);
            }
            self.sort = usize::from(self.grouped() || self.bin());
            self.rev = false
        }
        self.load(true)
    }
    fn history(&mut self, back: bool) {
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        let Some(p) = from.pop() else {
            return;
        };
        let old = std::mem::replace(&mut self.path, p);
        to.push(old.clone());
        self.leave();
        self.sort = usize::from(self.grouped() || self.bin());
        self.rev = false;
        self.pick = Some((vec![old], false));
        self.load(true)
    }
    pub fn refresh(&mut self) {
        if self.found {
            self.start_search()
        } else {
            self.load(false)
        }
    }
    /// Read the folder again. A fresh start clears the view, otherwise it stays until the
    /// new listing is ready.
    pub fn load(&mut self, fresh: bool) {
        if !self.hwnd.is_null() {
            unsafe {
                KillTimer(self.hwnd, 2);
            }
        }
        let g = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
        self.fresh = fresh || self.loading.is_some() && self.fresh;
        if fresh {
            self.restore = None;
            self.clear_list();
            self.watcher = None;
            self.scroll.snap(0.)
        }
        if self.loading.is_none() {
            self.loading = Some(Instant::now())
        }
        if self.watcher.is_none() && self.real() && !self.hwnd.is_null() {
            self.watcher = Some(Watcher::new(self.path.clone(), self.tx.clone()))
        }
        let (p, hidden, order, sizes, tx) = (
            self.path.clone(),
            self.hidden,
            self.order(),
            self.sizes && self.real(),
            self.tx.clone(),
        );
        thread::spawn(move || {
            let result = scan(&p, hidden, order, g);
            if cancelled(g) {
                return;
            }
            let dirs: Vec<_> = match &result {
                Ok(list) if sizes => list
                    .iter()
                    .filter(|i| i.dir)
                    .map(|i| (i.id, i.path.clone()))
                    .collect(),
                _ => vec![],
            };
            if tx.send(Event::List(g, result)).is_err() || dirs.is_empty() {
                return;
            }
            // A few folders at a time: most of the wait is the disk.
            let next = std::sync::atomic::AtomicUsize::new(0);
            thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        while let Some((id, d)) = dirs.get(next.fetch_add(1, Ordering::Relaxed)) {
                            if cancelled(g) {
                                break;
                            }
                            let size = total(d, &|| cancelled(g));
                            if !cancelled(g) {
                                let _ = tx.send(Event::Size(g, *id, size));
                            }
                        }
                    });
                }
            });
            let _ = tx.send(Event::SizesDone(g));
        });
    }
    fn clear_list(&mut self) {
        self.sel.clear();
        self.items = vec![];
        self.indices.clear();
        self.version += 1;
        self.anchor = 0;
        self.focus = 0
    }
    pub fn find_drives(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Drives(drives()));
        });
    }
    pub fn start_search(&mut self) {
        let g = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
        self.found = true;
        self.clear_list();
        self.scroll.snap(0.);
        self.loading = Some(Instant::now());
        let (root, q, hidden, tx) = (
            self.path.clone(),
            Query::new(&self.query),
            self.hidden,
            self.tx.clone(),
        );
        thread::spawn(move || {
            let roots = if root.as_os_str().is_empty() {
                drives().into_iter().map(|d| d.path).collect()
            } else {
                vec![root]
            };
            for root in roots {
                search(&root, &q, hidden, g, |batch| {
                    let _ = tx.send(Event::Found(g, batch));
                })
            }
            let _ = tx.send(Event::FoundAll(g));
        });
    }
    /// React to a changed search text.
    pub fn searched(&mut self) {
        self.query = self.field.text.clone();
        if self.deep && !self.bin() && !self.query.trim().is_empty() {
            if self.hwnd.is_null() {
                self.start_search()
            } else {
                unsafe {
                    SetTimer(self.hwnd, 4, 260, None);
                }
            }
        } else if self.found {
            self.found = false;
            self.load(true)
        } else {
            self.filter()
        }
    }
    pub fn filter(&mut self) {
        self.sel.clear();
        self.scroll.snap(0.);
        self.index()
    }
    fn index(&mut self) {
        self.version += 1;
        let q = Query::new(if self.found { "" } else { &self.query });
        self.indices.clear();
        self.indices
            .extend((0..self.items.len()).filter(|&n| q.matches(&self.items[n].name)));
        self.focus = self.indices.first().copied().unwrap_or(0);
        self.anchor = self.focus
    }
    /// Change the listing while the same files stay selected.
    fn keeping(&mut self, change: impl FnOnce(&mut Self)) {
        let chosen: BTreeSet<PathBuf> = self.paths().into_iter().collect();
        let focus = self.items.get(self.focus).map(|i| i.path.clone());
        change(self);
        self.index();
        self.choose(&chosen);
        if let Some(n) = focus.and_then(|p| self.items.iter().position(|i| i.path == p)) {
            self.focus = n;
            self.anchor = n
        }
    }
    fn choose(&mut self, paths: &BTreeSet<PathBuf>) {
        if paths.is_empty() {
            self.sel.clear();
            return;
        }
        self.sel = self
            .indices
            .iter()
            .copied()
            .filter(|&n| paths.contains(&self.items[n].path))
            .collect();
        if let Some(&first) = self.sel.first() {
            self.focus = first;
            self.anchor = first
        }
    }
    fn listed(&mut self, mut v: Vec<Item>) {
        if !self.fresh && self.sizes {
            // Known folder sizes stay visible while they are counted again.
            let old: std::collections::HashMap<_, _> = self
                .items
                .iter()
                .filter(|i| i.dir && i.size.is_some())
                .map(|i| (&i.path, i.size))
                .collect();
            for i in v.iter_mut().filter(|i| i.dir) {
                i.size = old.get(&i.path).copied().flatten()
            }
        }
        if self.fresh {
            self.items = v;
            self.index();
            self.enter.snap(0.);
            self.enter.to = 1.;
            if let Some((pos, chosen)) = self.restore.take() {
                self.scroll.snap(pos);
                self.choose(&chosen)
            }
        } else {
            self.keeping(|a| a.items = v)
        }
        self.fresh = false;
        if let Some((paths, edit)) = self.pick.take() {
            let paths: BTreeSet<_> = paths.into_iter().collect();
            if self.items.iter().any(|i| paths.contains(&i.path)) {
                self.choose(&paths);
                let (w, h) = self.size;
                self.arrange(w);
                self.reveal(self.focus, h);
                self.scroll.snap(self.scroll.to);
                if edit {
                    unsafe { self.act(Act::Rename) }
                }
            }
        }
    }
    pub fn poll(&mut self) -> bool {
        let mut drawn = false;
        while let Ok(e) = self.rx.try_recv() {
            if let Event::Thumb(key, image) = e {
                self.thumbs.accept(key, image);
                let (w, h) = self.size;
                self.touch(self.content(w, h));
                if self.pane_open(w) {
                    self.touch([w - 300, 48, 300, h - 48])
                }
                if self.dialog.is_some() {
                    self.dirty = true
                }
                drawn = true;
                continue;
            }
            self.dirty = true;
            drawn = true;
            match e {
                Event::Changed(id) => {
                    if self.watcher.as_ref().is_some_and(|w| w.id == id) && !self.found {
                        unsafe {
                            SetTimer(self.hwnd, 2, 350, None);
                        }
                    }
                }
                Event::List(g, r) if !cancelled(g) => {
                    self.loading = None;
                    match r {
                        Ok(v) => self.listed(v),
                        Err(e) => {
                            let gone = !self.fresh && self.real() && !self.path.is_dir();
                            if let Some(p) =
                                gone.then(|| self.path.ancestors().find(|p| p.is_dir()))
                            {
                                self.go(p.unwrap_or(Path::new("")).to_owned());
                                continue;
                            }
                            self.clear_list();
                            self.note = e.to_string()
                        }
                    }
                }
                Event::Found(g, v) if !cancelled(g) => {
                    let base = self.items.len() as u32;
                    self.keeping(|a| {
                        a.items.extend(v.into_iter().enumerate().map(|(n, mut i)| {
                            i.id = base + n as u32;
                            i
                        }))
                    });
                    self.enter.snap(1.)
                }
                Event::FoundAll(g) if !cancelled(g) => {
                    self.loading = None;
                    let order = self.order();
                    self.keeping(|a| {
                        rank(&mut a.items);
                        model::sort(&mut a.items, order)
                    });
                    if self.items.len() >= FOUND_LIMIT {
                        self.note = tr(
                            "Pokazano pierwsze 20 000 wyników",
                            "Showing the first 20,000 results",
                        )
                        .into()
                    }
                }
                Event::Size(g, id, s) if !cancelled(g) => {
                    if let Some(i) = self.items.iter_mut().find(|i| i.id == id) {
                        i.size = s
                    }
                }
                Event::SizesDone(g) if !cancelled(g) && self.sort == 2 => {
                    let order = self.order();
                    self.keeping(|a| model::sort(&mut a.items, order))
                }
                Event::Apps(id, names) => {
                    if let Some(p) = self.chooser.as_mut().filter(|p| p.id == id) {
                        p.ready(names)
                    }
                }
                Event::Note(s) => self.note = s,
                Event::Progress(n) => self.percent = n,
                Event::Done(f) => self.finished(*f),
                Event::Info(t, s) if t == self.prop => {
                    let size = s
                        .map(|n| format!("{}  ({n} B)", bytes(n)))
                        .unwrap_or_else(|| tr("Niedostępny", "Unavailable").into());
                    if let Some(f) = self.facts.iter_mut().find(|f| f.0 == tr("Rozmiar", "Size")) {
                        f.1 = size
                    }
                }
                Event::Peeked(info) => {
                    if self.info_wait == info.path {
                        self.info_wait = PathBuf::new();
                        self.info = info
                    }
                }
                Event::Drives(v) => {
                    self.drives = v;
                    if self.pc() && !self.found {
                        self.load(false)
                    }
                }
                _ => (),
            }
        }
        drawn
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        self.sel
            .iter()
            .filter_map(|&n| Some(self.items.get(n)?.path.clone()))
            .collect()
    }
    pub fn select(&mut self, n: usize, ctrl: bool, shift: bool) {
        if n >= self.items.len() {
            return;
        }
        self.focus = n;
        if !ctrl {
            self.sel.clear()
        }
        if shift {
            let range = n.min(self.anchor)..=n.max(self.anchor);
            self.sel
                .extend(self.indices.iter().copied().filter(|v| range.contains(v)))
        } else {
            self.anchor = n;
            if !self.sel.insert(n) {
                self.sel.remove(&n);
            }
        }
        self.reveal(n, self.size.1)
    }
    /// Run a file operation in the background and remember it for undo.
    pub fn work(&mut self, op: ops::Op, way: Way) {
        if self.busy {
            self.note = tr(
                "Poczekaj na zakończenie operacji",
                "Wait for the file operation to finish",
            )
            .into();
            return;
        }
        self.job(way, move |hwnd, report| {
            let made = ops::run(hwnd, &op, report);
            let (made, error) = match made {
                Ok(made) => (made, None),
                Err(e) => (vec![], Some(e.to_string())),
            };
            (ops::Done { op, made }, error)
        })
    }
    fn job(
        &mut self,
        way: Way,
        f: impl FnOnce(usize, ops::Report) -> (ops::Done, Option<String>) + Send + 'static,
    ) {
        self.busy = true;
        self.percent = 0;
        self.note.clear();
        self.offer = false;
        self.stop = Default::default();
        let (tx, stop, hwnd) = (self.tx.clone(), self.stop.clone(), self.hwnd as usize);
        thread::spawn(move || unsafe {
            let ole = windows_sys::Win32::System::Ole::OleInitialize(null());
            let last = std::cell::Cell::new(0);
            let report = |n: u32| {
                if n != last.replace(n) {
                    let _ = tx.send(Event::Progress(n));
                }
                !stop.load(Ordering::Relaxed)
            };
            let (done, error) = f(hwnd, &report);
            let _ = tx.send(Event::Done(Box::new(Finish { done, way, error })));
            if ole >= 0 {
                windows_sys::Win32::System::Ole::OleUninitialize()
            }
        });
    }
    fn finished(&mut self, f: Finish) {
        self.busy = false;
        let Finish { done, way, error } = f;
        let ok = error.is_none();
        let count = done.made.len();
        self.note = match (&error, way) {
            (Some(e), _) => e.clone(),
            (None, Way::Undo) => format!("{} {}", tr("Cofnięto:", "Undone:"), done.name()),
            _ => match &done.op {
                ops::Op::Transfer { cut, .. } if count > 0 => format!(
                    "{} {count}",
                    if *cut {
                        tr("Przeniesiono:", "Moved:")
                    } else {
                        tr("Skopiowano:", "Copied:")
                    }
                ),
                ops::Op::Recycle(_) => format!(
                    "{} {count}",
                    tr("Przeniesiono do Kosza:", "Moved to the Recycle Bin:")
                ),
                ops::Op::Zip { to, .. } => format!("{} {}", tr("Gotowe:", "Ready:"), label(to)),
                ops::Op::Unzip { to, .. } => {
                    format!("{} {}", tr("Wypakowano do:", "Extracted to:"), label(to))
                }
                ops::Op::Restore(l) => format!("{} {}", tr("Przywrócono:", "Restored:"), l.len()),
                _ => String::new(),
            },
        };
        if way != Way::Undo && ok {
            if !self.found {
                let edit = matches!(done.op, ops::Op::Create { .. }) && way == Way::Run;
                let made: Vec<_> = done.made.iter().map(|m| m.1.clone()).collect();
                if made.iter().any(|p| p.parent() == Some(&self.path)) {
                    self.pick = Some((made, edit))
                }
            }
            if done.can_undo() {
                self.offer = !self.note.is_empty();
                self.undo.push(done);
                if self.undo.len() > 50 {
                    self.undo.remove(0);
                }
                if way == Way::Run {
                    self.redo.clear()
                }
            } else if matches!(done.op, ops::Op::Erase(_) | ops::Op::Purge(_)) {
                // The step before a permanent one may depend on files that are gone.
                self.undo.clear();
                self.redo.clear()
            }
        } else if ok {
            let back: Vec<PathBuf> = match &done.op {
                ops::Op::Recycle(_) | ops::Op::Rename(_) | ops::Op::Transfer { cut: true, .. } => {
                    done.made.iter().map(|m| m.0.clone()).collect()
                }
                _ => vec![],
            };
            if !self.found && back.iter().any(|p| p.parent() == Some(&self.path)) {
                self.pick = Some((back, false))
            }
            self.redo.push(done)
        }
        self.find_drives();
        if self.pc() {
            return;
        }
        self.refresh()
    }
    pub fn target(&self) -> Option<PathBuf> {
        if self.bin() {
            return None;
        }
        if self.sel.len() == 1 {
            return self.chosen().filter(|i| i.dir).map(|i| i.path.clone());
        }
        (self.sel.is_empty() && !self.pc()).then(|| self.path.clone())
    }
    pub fn edit(&mut self, a: Act, field: Field) {
        self.mode = Some(a);
        self.field = field;
        self.note.clear();
        self.offer = false
    }
    pub fn show(&mut self, a: Act) {
        self.dialog = Some(a);
        self.mode = None;
        self.pop.snap(if self.smooth { 0. } else { 1. });
        self.pop.to = 1.
    }
    pub fn crumbs(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = if self.pc() || self.bin() {
            vec![]
        } else {
            self.path
                .ancestors()
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_owned)
                .collect()
        };
        v.push(PathBuf::new());
        v.reverse();
        v
    }
    pub unsafe fn act(&mut self, a: Act) {
        use Act::*;
        self.menu = None;
        let real = self.real();
        let some = !self.sel.is_empty();
        match a {
            IconMode(n) => {
                self.style.icons = n;
                self.thumbs.clear();
                self.save()
            }
            Accent(n) => {
                self.style.accent = n;
                self.save()
            }
            Language(en) => {
                EN.store(en, Ordering::Relaxed);
                self.note.clear();
                self.info = Default::default();
                self.save();
                self.find_drives()
            }
            NewTab => self.add_tab(PathBuf::new()),
            Tab(n) => self.switch(n),
            CloseTab(n) => self.close_tab(n),
            PrevTab => self.cycle(true),
            NextTab => self.cycle(false),
            Reopen => {
                if let Some(p) = self.closed.pop() {
                    self.add_tab(p)
                }
            }
            OpenTab => {
                let list: Vec<PathBuf> = if some {
                    let dirs = self.sel.iter().filter_map(|&n| self.items.get(n));
                    dirs.filter(|i| i.dir && i.trash.is_none())
                        .map(|i| i.path.clone())
                        .collect()
                } else {
                    self.target().into_iter().collect()
                };
                for p in list.into_iter().take(20) {
                    self.add_tab(p)
                }
            }
            Window => {
                let p = self.target().unwrap_or_default();
                if !shell::new_window(&p) {
                    self.note = tr("Nie udało się otworzyć okna", "Could not open a window").into()
                }
            }
            Settings => self.show(Settings),
            Material(v) => {
                self.style.mode = v;
                self.apply_style();
                self.save()
            }
            ResetStyle => {
                self.style = Style::default();
                self.thumbs.clear();
                self.apply_style();
                self.save()
            }
            Slider(n) => {
                self.slider = Some(n);
                SetCapture(self.hwnd);
                self.adjust()
            }
            Search => self.edit(Search, Field::new(self.query.clone())),
            Deep => {
                self.deep = !self.deep;
                if self.mode != Some(Search) {
                    self.edit(Search, Field::new(self.query.clone()))
                }
                self.searched()
            }
            ClearSearch => {
                self.mode = None;
                self.query.clear();
                if self.found {
                    self.found = false;
                    self.load(true)
                } else {
                    self.keeping(|_| ())
                }
            }
            Back => self.history(true),
            Forward => self.history(false),
            Up => {
                if !self.pc() {
                    let old = self.path.clone();
                    self.go(self.path.parent().unwrap_or(Path::new("")).to_owned());
                    self.pick = Some((vec![old], false))
                }
            }
            Computer => self.go(PathBuf::new()),
            Bin => self.go(BIN.into()),
            Crumb(n) => {
                if let Some(p) = self.crumbs().get(n) {
                    self.go(p.clone())
                }
            }
            Drive(n) => {
                if let Some(d) = self.drives.get(n) {
                    self.go(d.path.clone())
                }
            }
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
                    self.save()
                }
            }
            Refresh => {
                self.thumbs.clear();
                self.info = Default::default();
                self.find_drives();
                self.refresh()
            }
            Hidden | Sizes => {
                if a == Hidden {
                    self.hidden = !self.hidden
                } else {
                    self.sizes = !self.sizes;
                    if !self.sizes {
                        for i in self.items.iter_mut().filter(|i| i.dir) {
                            i.size = None
                        }
                    }
                }
                self.refresh();
                self.save()
            }
            View(n) => {
                let focus = self.focus;
                self.view = n;
                self.save();
                self.arrange(self.size.0);
                self.reveal(focus, self.size.1);
                self.scroll.snap(self.scroll.to)
            }
            Pane => {
                self.pane = !self.pane;
                if self.pane && !self.pane_open(self.size.0) {
                    self.note = tr(
                        "Poszerz okno, aby zobaczyć podgląd",
                        "Widen the window to see the preview",
                    )
                    .into()
                }
                self.save()
            }
            Sort(n) => {
                self.rev = self.sort == n && !self.rev;
                self.sort = n;
                let order = self.order();
                self.keeping(|a| model::sort(&mut a.items, order));
                self.scroll.snap(0.)
            }
            All => self.sel = self.indices.iter().copied().collect(),
            Invert => {
                let old = std::mem::take(&mut self.sel);
                self.sel = self
                    .indices
                    .iter()
                    .copied()
                    .filter(|n| !old.contains(n))
                    .collect()
            }
            OpenWith | UseApp(_) | AppStep(_) | AppPage(_) => self.app_action(a),
            BrowseApp => {
                if let Some(p) = &self.chooser {
                    self.after = Some(After::Browse(p.path().to_owned()))
                }
            }
            Open if self.bin() => (),
            Open => {
                self.dialog = None;
                let Some(i) = self.sel.first().and_then(|&n| self.items.get(n)) else {
                    return;
                };
                if i.dir {
                    self.go(i.path.clone());
                    return;
                }
                if i.ext == "lnk" {
                    if let Some(p) = shell::folder_link(&i.path) {
                        self.go(p);
                        return;
                    }
                }
                let all = self.sel.iter().filter_map(|&n| self.items.get(n));
                let files: Vec<_> = all.filter(|i| !i.dir).map(|i| i.path.clone()).collect();
                for p in files.iter().take(15) {
                    if !shell::open(self.hwnd, p, None) {
                        self.note = tr("Nie udało się otworzyć pliku", "Could not open file").into()
                    }
                }
            }
            RunAs => {
                if let Some(i) = self.chosen().filter(|i| !i.dir) {
                    shell::open(self.hwnd, &i.path, Some("runas"));
                }
            }
            Reveal => {
                if let Some(p) = self.chosen().map(|i| i.path.clone()) {
                    self.go(p.parent().unwrap_or(Path::new("")).to_owned());
                    self.pick = Some((vec![p], false))
                }
            }
            Peek if some && !self.bin() => {
                let n = *self.sel.first().unwrap();
                self.select(n, false, false);
                self.show(Peek)
            }
            PeekStep(next) => {
                let at = self.indices.binary_search(&self.focus).unwrap_or(0);
                let to = if next { at + 1 } else { at.wrapping_sub(1) };
                if let Some(&n) = self.indices.get(to) {
                    self.select(n, false, false)
                }
            }
            Address => {
                let text = if self.real() {
                    self.path.to_string_lossy().into()
                } else {
                    String::new()
                };
                self.edit(a, Field::new(text))
            }
            New | NewFile if real => {
                let name = if a == New {
                    tr("Nowy folder", "New folder").to_owned()
                } else {
                    format!("{}.txt", tr("Nowy plik", "New file"))
                };
                if self.found {
                    self.act(ClearSearch)
                }
                let path = free_name(&self.path, &name);
                self.work(
                    ops::Op::Create {
                        path,
                        dir: a == New,
                    },
                    Way::Run,
                )
            }
            Rename if real && self.sel.len() == 1 => {
                let i = &self.items[*self.sel.first().unwrap()];
                let field = if i.dir {
                    Field::new(i.name.clone())
                } else {
                    Field::stem(i.name.clone())
                };
                self.reveal(self.focus, self.size.1);
                self.edit(a, field)
            }
            Rename if real && some => {
                let first = &self.items[*self.sel.first().unwrap()];
                let stem = first.path.file_stem().unwrap_or_default();
                self.field = Field::new(stem.to_string_lossy().into_owned());
                self.show(a)
            }
            Delete | Erase if self.bin() && some => self.show(Erase),
            Delete | Erase if real && some => self.show(a),
            EmptyBin if self.bin() && !self.items.is_empty() => self.show(a),
            Restore if self.bin() && some => {
                let list = self.deleted(true);
                self.work(ops::Op::Restore(list), Way::Run)
            }
            Props if some || !self.pc() => self.properties(),
            Sheet => {
                let mut p = self.paths();
                if p.is_empty() {
                    p.push(self.path.clone())
                }
                self.dialog = None;
                if !shell::properties(self.hwnd, &p) {
                    self.note = tr("Właściwości niedostępne", "Properties unavailable").into()
                }
            }
            Copy | Cut | CopyPath if (real && some) || (a == CopyPath && !self.bin()) => {
                let mut p = self.paths();
                if p.is_empty() {
                    p.push(self.path.clone())
                }
                let n = p.len();
                self.cut.clear();
                self.offer = false;
                self.note = if !clip::copy(self.hwnd, &p, a == Cut, a == CopyPath) {
                    tr("Schowek niedostępny", "Clipboard unavailable").into()
                } else if a == Cut {
                    self.cut = p.into_iter().collect();
                    format!("{} {n}", tr("Wycięto:", "Cut:"))
                } else {
                    format!("{} {n}", tr("W schowku:", "On the clipboard:"))
                }
            }
            Paste if real => {
                let (paths, cut) = clip::read(self.hwnd);
                if paths.is_empty() {
                    self.note = tr("Schowek nie zawiera plików", "No files on the clipboard").into()
                } else {
                    self.cut.clear();
                    let dir = self.path.clone();
                    self.work(ops::Op::Transfer { paths, dir, cut }, Way::Run);
                    if cut {
                        clip::empty(self.hwnd)
                    }
                }
            }
            Duplicate if real && some => {
                let paths = self.paths();
                let dir = paths[0].parent().unwrap_or(&self.path).to_owned();
                if paths.iter().any(|p| p.parent() != Some(&dir)) {
                    // One operation has one destination, and copies belong beside their originals.
                    self.note = tr(
                        "Zaznacz elementy z jednego folderu",
                        "Select items from one folder",
                    )
                    .into();
                    return;
                }
                let cut = false;
                self.work(ops::Op::Transfer { paths, dir, cut }, Way::Run)
            }
            Shortcut if real && some => {
                let (paths, dir) = (self.paths(), self.path.clone());
                self.work(ops::Op::Shortcut { paths, dir }, Way::Run)
            }
            Zip if real && some => {
                let paths = self.paths();
                let base = if paths.len() == 1 {
                    let name = if paths[0].is_dir() {
                        paths[0].file_name()
                    } else {
                        paths[0].file_stem()
                    };
                    name.unwrap_or_default().to_string_lossy().into_owned()
                } else {
                    label(&self.path)
                };
                let base = base.replace([':', '\\'], "");
                let dir = paths[0].parent().unwrap_or(&self.path);
                let to = free_name(dir, &format!("{base}.zip"));
                self.work(ops::Op::Zip { paths, to }, Way::Run)
            }
            Unzip if real => {
                if let Some(file) = self.chosen().map(|i| i.path.clone()) {
                    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
                    let stem = stem.trim_end_matches(".tar").trim_end_matches([' ', '.']);
                    let to = free_name(file.parent().unwrap_or(&self.path), stem);
                    self.work(ops::Op::Unzip { file, to }, Way::Run)
                }
            }
            Terminal => {
                if let Some(p) = self.target().or_else(|| real.then(|| self.path.clone())) {
                    if !shell::terminal(&p) {
                        self.note = tr(
                            "Nie udało się otworzyć terminala",
                            "Could not open a terminal",
                        )
                        .into()
                    }
                }
            }
            Native if !self.bin() && (some || real) => {
                self.after = Some(After::Native(self.paths(), self.path.clone()))
            }
            Undo => {
                if self.busy {
                    return;
                }
                match self.undo.pop() {
                    Some(done) => self.job(Way::Undo, move |hwnd, _| {
                        let error = ops::undo(hwnd, &done).err().map(|e| e.to_string());
                        (done, error)
                    }),
                    None => self.note = tr("Nie ma czego cofnąć", "Nothing to undo").into(),
                }
            }
            Redo => {
                if !self.busy {
                    if let Some(done) = self.redo.pop() {
                        self.work(done.op, Way::Redo)
                    }
                }
            }
            Stop => self.stop.store(true, Ordering::Relaxed),
            Dismiss => {
                self.note.clear();
                self.offer = false
            }
            Cancel => {
                self.dialog = None;
                self.chooser = None
            }
            Confirm => self.confirm(),
            Min => {
                PostMessageW(self.hwnd, WM_SYSCOMMAND, SC_MINIMIZE as _, 0);
            }
            Max => {
                let how = if IsZoomed(self.hwnd) != 0 {
                    SC_RESTORE
                } else {
                    SC_MAXIMIZE
                };
                PostMessageW(self.hwnd, WM_SYSCOMMAND, how as _, 0);
            }
            Close => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
            Menu => self.popup(Kind::Context, self.mouse),
            NewMenu | ViewMenu => {
                let kind = if a == NewMenu { Kind::New } else { Kind::View };
                let b = self.hits.iter().find(|h| h.1 == a).map(|h| h.0);
                let [x, y, _, h] = b.unwrap_or([self.mouse.0, self.mouse.1, 0, 0]);
                self.popup(kind, (x, y + h + 10))
            }
            _ => (),
        }
    }
    fn deleted(&self, chosen: bool) -> Vec<trash::TrashItem> {
        self.items
            .iter()
            .enumerate()
            .filter(|(n, _)| !chosen || self.sel.contains(n))
            .filter_map(|(_, i)| i.trash.as_deref().cloned())
            .collect()
    }
    fn properties(&mut self) {
        let mut paths = self.paths();
        if paths.is_empty() {
            paths.push(self.path.clone())
        }
        let one = self.sel.first().and_then(|&n| self.items.get(n));
        let many = self.sel.len() > 1;
        let name = if many {
            format!("{}: {}", tr("Zaznaczone", "Selected"), self.sel.len())
        } else {
            one.map_or_else(|| label(&self.path), |i| i.name.clone())
        };
        let wait = tr("Obliczanie…", "Calculating…").to_owned();
        let mut facts = vec![(tr("Nazwa", "Name"), name)];
        if self.bin() {
            if let Some(i) = one.filter(|_| !many) {
                let from = i.place.clone().unwrap_or_default();
                facts.push((tr("Skąd", "From"), from));
            }
            let sum: u64 = self
                .items
                .iter()
                .enumerate()
                .filter(|(n, _)| self.sel.is_empty() || self.sel.contains(n))
                .filter_map(|(_, i)| i.size)
                .sum();
            facts.push((tr("Rozmiar", "Size"), bytes(sum)));
            self.facts = facts;
            self.show(Act::Props);
            return;
        }
        let place = paths[0].parent().unwrap_or(Path::new(""));
        facts.push((tr("Lokalizacja", "Location"), place.display().to_string()));
        if let Some((free, all)) = one.and_then(|i| i.space) {
            facts.push((tr("Wolne", "Free"), bytes(free)));
            facts.push((tr("Pojemność", "Capacity"), bytes(all)));
            self.facts = facts;
            self.show(Act::Props);
            return;
        }
        facts.push((tr("Rozmiar", "Size"), wait));
        if let Some(m) = fs::symlink_metadata(&paths[0]).ok().filter(|_| !many) {
            use std::os::windows::fs::MetadataExt;
            let kind = one.map_or_else(|| "Folder".into(), peek::kind_name);
            facts.push((tr("Typ", "Type"), kind));
            if let Ok(t) = m.created() {
                facts.push((tr("Utworzono", "Created"), peek::stamp(t)))
            }
            if let Ok(t) = m.modified() {
                facts.push((tr("Zmieniono", "Modified"), peek::stamp(t)))
            }
            let flags = [
                (1, tr("tylko do odczytu", "read-only")),
                (2, tr("ukryty", "hidden")),
                (4, tr("systemowy", "system")),
                (0x800, tr("skompresowany", "compressed")),
                (0x400, tr("łącze", "link")),
            ];
            let on = flags.iter().filter(|f| m.file_attributes() & f.0 != 0);
            let on: Vec<_> = on.map(|f| f.1).collect();
            if !on.is_empty() {
                facts.push((tr("Atrybuty", "Attributes"), on.join(", ")))
            }
        }
        self.facts = facts;
        self.show(Act::Props);
        self.prop += 1;
        let (t, tx, g) = (
            self.prop,
            self.tx.clone(),
            GENERATION.load(Ordering::Relaxed),
        );
        thread::spawn(move || {
            let size = paths.iter().try_fold(0u64, |sum, p| {
                let m = fs::symlink_metadata(p).ok()?;
                sum.checked_add(if m.is_dir() {
                    total(p, &|| cancelled(g))?
                } else {
                    m.len()
                })
            });
            let _ = tx.send(Event::Info(t, size));
        });
    }
    unsafe fn confirm(&mut self) {
        use Act::*;
        if let Some(mode) = self.mode.take() {
            match mode {
                Address => {
                    let text = self.field.text.trim().trim_matches('"');
                    let p = PathBuf::from(expand(text));
                    let p = if p.is_absolute() || p.as_os_str().is_empty() {
                        p
                    } else if p.as_os_str().len() == 2 && text.ends_with(':') {
                        PathBuf::from(format!("{text}\\"))
                    } else {
                        self.path.join(p)
                    };
                    if p.is_file() {
                        self.go(p.parent().unwrap_or(Path::new("")).to_owned());
                        self.pick = Some((vec![p], false))
                    } else {
                        self.go(p)
                    }
                }
                Rename => {
                    let Some(old) = self.chosen().map(|i| i.path.clone()) else {
                        return;
                    };
                    let name = self.field.text.trim().to_owned();
                    if name == label(&old) {
                        return;
                    }
                    if !valid(&name) {
                        self.note = tr("Nieprawidłowa nazwa", "Invalid name").into();
                        return;
                    }
                    let to = old.with_file_name(name);
                    self.work(ops::Op::Rename(vec![(old, to)]), Way::Run)
                }
                _ => (),
            }
            return;
        }
        match self.dialog.take() {
            Some(Rename) => {
                let name = self.field.text.trim().to_owned();
                if !valid(&name) {
                    self.note = tr("Nieprawidłowa nazwa", "Invalid name").into();
                    return;
                }
                let list = ops::numbered(&self.paths(), &name);
                self.work(ops::Op::Rename(list), Way::Run)
            }
            Some(Delete) => self.work(ops::Op::Recycle(self.paths()), Way::Run),
            Some(Erase) if self.bin() => self.work(ops::Op::Purge(self.deleted(true)), Way::Run),
            Some(Erase) => self.work(ops::Op::Erase(self.paths()), Way::Run),
            Some(EmptyBin) => self.work(ops::Op::Purge(self.deleted(false)), Way::Run),
            _ => (),
        }
    }
    /// Complete a path in the address field from the folders on disk.
    fn complete(&mut self) {
        let text = expand(&self.field.text);
        let cut = text.rfind(['\\', '/']).map_or(0, |n| n + 1);
        let (dir, start) = text.split_at(cut);
        let base = if dir.is_empty() {
            self.path.clone()
        } else {
            PathBuf::from(dir)
        };
        let start = start.to_lowercase();
        let Ok(list) = fs::read_dir(&base) else {
            return;
        };
        let mut names: Vec<String> = list
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.to_lowercase().starts_with(&start))
            .collect();
        names.sort_by_cached_key(|n| sort_key(n));
        if let Some(name) = names.first() {
            let text = format!("{dir}{name}\\");
            self.field = Field::new(text);
            self.field.mark = self.field.cur
        }
    }
    pub unsafe fn key(&mut self, k: u32) {
        use Act::*;
        let (ctrl, shift, alt) = (down(17), down(16), down(18));
        if self.menu.is_some() {
            self.menu_key(k);
            return;
        }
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
        if let Some(a) = self.dialog {
            match (a, k) {
                (_, 27) | (Peek, 32) => self.act(Cancel),
                (Peek, 13) => self.act(Open),
                (Peek, 37 | 38) => self.act(PeekStep(false)),
                (Peek, 39 | 40) => self.act(PeekStep(true)),
                (Peek, 33) => self.info.top = self.info.top.saturating_sub(20),
                (Peek, 34) => self.info.top += 20,
                (Peek, _) => (),
                (_, 13) => self.act(Confirm),
                (Rename, _) => {
                    self.field.key(self.hwnd, k, ctrl, shift);
                }
                _ => (),
            }
            return;
        }
        if ctrl {
            let a = match k {
                84 if shift => Some(Reopen),
                84 => Some(NewTab),
                87 => Some(CloseTab(self.active)),
                9 => Some(if shift { PrevTab } else { NextTab }),
                78 if !shift => Some(Window),
                49..=56 if !shift => Some(Tab(k as usize - 49)),
                57 if !shift => Some(Tab(self.tabs.len() - 1)),
                49..=52 => Some(View(k as u8 - 49)),
                188 => Some(Settings),
                76 => Some(Address),
                _ => None,
            };
            if let Some(a) = a {
                self.act(a);
                return;
            }
        }
        if let Some(mode) = self.mode {
            match k {
                27 if mode == Search => self.act(ClearSearch),
                27 => self.mode = None,
                13 if mode == Search => {
                    self.mode = None;
                    if let Some(&n) = self.indices.first() {
                        self.select(n, false, false)
                    }
                }
                40 if mode == Search => {
                    self.mode = None;
                    if let Some(&n) = self.indices.first() {
                        self.select(n, false, false)
                    }
                }
                13 => self.act(Confirm),
                9 if mode == Address => self.complete(),
                _ => {
                    if self.field.key(self.hwnd, k, ctrl, shift) && mode == Search {
                        self.searched()
                    }
                }
            }
            return;
        }
        if k == 27 {
            if !self.query.is_empty() {
                self.act(ClearSearch)
            } else if !self.cut.is_empty() {
                self.cut.clear();
                clip::empty(self.hwnd);
                self.act(Dismiss)
            } else if !self.sel.is_empty() {
                self.sel.clear()
            } else {
                self.act(Dismiss)
            }
            return;
        }
        let a = match (ctrl, k) {
            (true, 70) => Search,
            (true, 69) => {
                self.deep = true;
                Search
            }
            (true, 65) => All,
            (true, 73) if shift => Invert,
            (true, 67) if shift => CopyPath,
            (true, 67) => Copy,
            (true, 88) => Cut,
            (true, 86) => Paste,
            (true, 90) if shift => Redo,
            (true, 90) => Undo,
            (true, 89) => Redo,
            (true, 68) => Delete,
            (true, 72) => Hidden,
            (true, 79) if shift => OpenWith,
            (true, 78) => New,
            (true, 192) => Terminal,
            (true, 13) => OpenTab,
            (_, 112) => Settings,
            (_, 113) => Rename,
            (_, 114) => Search,
            (_, 116) => Refresh,
            (_, 46) if shift => Erase,
            (_, 46) => Delete,
            (_, 8) => Back,
            (_, 13) if alt => Props,
            (_, 13) => Open,
            (_, 80) if alt => Pane,
            (_, 121) if shift => Native,
            (_, 37) if alt => Back,
            (_, 39) if alt => Forward,
            (_, 38) if alt => Up,
            (_, 33..=40) => {
                self.arrow(k, ctrl, shift);
                return;
            }
            (_, 93) => {
                let [x, y, ..] = self.spot(self.focus).unwrap_or([240, 140, 0, 0]);
                self.popup(Kind::Context, (x + 40, y + 20));
                return;
            }
            _ => return,
        };
        self.act(a)
    }
    fn arrow(&mut self, k: u32, ctrl: bool, shift: bool) {
        let Some(last) = self.indices.len().checked_sub(1) else {
            return;
        };
        let at = self.indices.binary_search(&self.focus).unwrap_or(0);
        let next = if self.sel.is_empty() && !ctrl && !matches!(k, 35 | 36) {
            at
        } else {
            match k {
                36 => 0,
                35 => last,
                37 if self.plan.cols > 1 => at.saturating_sub(1),
                39 if self.plan.cols > 1 => at + 1,
                37 | 39 => return,
                33 | 34 => {
                    let (w, h) = self.size;
                    let page = self.room(w, h) - 40.;
                    self.step(at, if k == 33 { -page } else { page })
                }
                _ => self.step(at, if k == 38 { -1. } else { 1. }),
            }
        };
        let n = self.indices[next.min(last)];
        if ctrl && !shift {
            self.focus = n;
            self.reveal(n, self.size.1)
        } else {
            self.select(n, false, shift)
        }
    }
    /// Jump to a name while typing it in the list.
    pub fn jump(&mut self, ch: char) {
        if self.typed.1.elapsed().as_millis() > 900 {
            self.typed.0.clear()
        }
        self.typed.1 = Instant::now();
        self.typed.0.extend(ch.to_lowercase());
        let text = &self.typed.0;
        // One repeated letter walks through its matches.
        let first = text.chars().next().unwrap();
        let single = text.chars().all(|c| c == first);
        let start = if single {
            first.to_string()
        } else {
            text.clone()
        };
        let at = self.indices.binary_search(&self.focus).unwrap_or(0);
        let from = at + usize::from(single && !self.sel.is_empty());
        let len = self.indices.len();
        let hit = (0..len)
            .map(|k| self.indices[(from + k) % len])
            .find(|&n| self.items[n].name.to_lowercase().starts_with(&start));
        if let Some(n) = hit {
            self.select(n, false, false)
        }
    }
    pub unsafe fn char(&mut self, ch: char) {
        if self.dialog == Some(Act::Rename) || self.mode.is_some() {
            self.field.insert(ch.encode_utf8(&mut [0; 4]));
            if self.mode == Some(Act::Search) {
                self.searched()
            }
        } else if self.dialog.is_none() && self.menu.is_none() {
            if ch == ' ' && self.typed.1.elapsed().as_millis() > 900 {
                self.act(Act::Peek)
            } else {
                self.jump(ch)
            }
        }
    }
    pub fn under(&self, p: (i32, i32)) -> Act {
        self.hits
            .iter()
            .rev()
            .find(|(b, _)| inside(*b, p))
            .map_or(Act::Empty, |h| h.1)
    }
    pub unsafe fn click(&mut self, m: u32) {
        use Act::*;
        let a = self.under(self.mouse);
        let left = matches!(m, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);
        if a == Caret {
            if left {
                if m == WM_LBUTTONDBLCLK {
                    self.field.point(self.mouse.0, false);
                    self.field.word()
                } else {
                    self.field.point(self.mouse.0, down(16));
                    self.marking = true;
                    SetCapture(self.hwnd);
                }
            }
            return;
        }
        if self.menu.take().is_some() {
            if left && a != Empty {
                self.act(a)
            } else if m == WM_RBUTTONDOWN {
                self.dirty = true
            }
            return;
        }
        if self.dialog.is_some() {
            if left && a != Empty {
                self.act(a)
            }
            return;
        }
        match self.mode {
            Some(Rename) => {
                self.act(Confirm);
                return;
            }
            Some(Search) if matches!(a, Deep | ClearSearch) => (),
            Some(_) => self.mode = None,
            None => (),
        }
        if m == WM_MBUTTONDOWN {
            let path = match a {
                Tab(n) | CloseTab(n) => {
                    self.close_tab(n);
                    None
                }
                Computer => Some(PathBuf::new()),
                Bin => Some(BIN.into()),
                Row(n) => self
                    .items
                    .get(n)
                    .filter(|i| i.dir && i.trash.is_none())
                    .map(|i| i.path.clone()),
                Pin(n) => self.pins.get(n).cloned(),
                Drive(n) => self.drives.get(n).map(|d| d.path.clone()),
                Crumb(n) => self.crumbs().get(n).cloned(),
                _ => None,
            };
            if let Some(p) = path {
                self.add_tab(p)
            }
            return;
        }
        if m == WM_RBUTTONDOWN {
            let kind = match a {
                Row(n) => {
                    if !self.sel.contains(&n) {
                        self.select(n, false, false)
                    }
                    Kind::Context
                }
                Pin(n) => Kind::Pin(n),
                Tab(n) | CloseTab(n) => Kind::Tab(n),
                Bin => Kind::Bin,
                Empty | Address | Crumb(_) => {
                    self.sel.clear();
                    Kind::Context
                }
                _ => return,
            };
            self.popup(kind, self.mouse);
            return;
        }
        match a {
            Row(n) => {
                if m == WM_LBUTTONDBLCLK {
                    self.select(n, false, false);
                    self.act(Open);
                    return;
                }
                let keep = self.sel.contains(&n) && !down(17) && !down(16);
                // The empty part of a row starts a selection box, as in Explorer.
                if !keep && !self.on_name(n) && !self.pc() {
                    self.start_band();
                    return;
                }
                if !keep {
                    self.select(n, down(17), down(16))
                }
                if self.sel.contains(&n) && self.real() {
                    self.press = Some((self.mouse, n, keep));
                    SetCapture(self.hwnd);
                }
            }
            Scroll => {
                self.drag = true;
                SetCapture(self.hwnd);
                self.slide()
            }
            Empty => {
                let (w, h) = self.size;
                if inside(self.content(w, h), self.mouse) && !self.indices.is_empty() {
                    self.start_band()
                } else {
                    self.sel.clear()
                }
            }
            _ => self.act(a),
        }
    }
    unsafe fn start_band(&mut self) {
        let base = if down(17) || down(16) {
            self.sel.clone()
        } else {
            BTreeSet::new()
        };
        self.band = Some(((self.mouse.0, self.mouse.1 + self.scroll.v as i32), base));
        SetCapture(self.hwnd);
    }
    /// A press without movement picks the row like a normal click.
    pub unsafe fn end_band(&mut self) {
        let Some((start, base)) = self.band.take() else {
            return;
        };
        let y = self.mouse.1 + self.scroll.v as i32;
        if (self.mouse.0 - start.0).abs() < 4 && (y - start.1).abs() < 4 {
            match self.under(self.mouse) {
                Act::Row(n) => {
                    self.sel = base;
                    self.select(n, down(17), down(16))
                }
                _ => self.sel.clear(),
            }
        }
    }
    pub fn slide(&mut self) {
        let (w, h) = self.size;
        let [_, y, _, len] = self.track(w, h);
        let k = ((self.mouse.1 - y) as f32 / len as f32).clamp(0., 1.);
        let room = self.room(w, h);
        let to = k * self.plan.height as f32 - room / 2.;
        self.scroll.snap(to.clamp(0., self.limit(w, h)))
    }
}
/// Replace %NAME% with environment variables.
fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let tail = &rest[a + 1..];
        let name = tail.find('%').map(|b| &tail[..b]);
        match name.filter(|n| !n.is_empty()).map(std::env::var) {
            Some(Ok(v)) => {
                out.push_str(&v);
                rest = &tail[name.unwrap().len() + 1..]
            }
            _ => {
                out.push('%');
                rest = tail
            }
        }
    }
    out + rest
}
/// Reports changes in one folder. Dropping it wakes and ends its thread at once.
pub struct Watcher {
    pub id: usize,
    stop: usize,
}
impl Watcher {
    pub fn new(dir: PathBuf, tx: Wake) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        use windows_sys::Win32::System::Threading::*;
        let stop = unsafe { CreateEventW(null(), 1, 0, null()) } as usize;
        thread::spawn(move || unsafe {
            let handle = FindFirstChangeNotificationW(
                wide(&dir).as_ptr(),
                0,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES,
            );
            if handle != INVALID_HANDLE_VALUE {
                let wait = [stop as HANDLE, handle];
                while WaitForMultipleObjects(2, wait.as_ptr(), 0, INFINITE) == WAIT_OBJECT_0 + 1 {
                    if tx.send(Event::Changed(id)).is_err() {
                        break;
                    }
                    // A long download changes the folder all the time. Group the reports.
                    if WaitForSingleObject(stop as HANDLE, 150) == WAIT_OBJECT_0
                        || FindNextChangeNotification(handle) == 0
                    {
                        break;
                    }
                }
                FindCloseChangeNotification(handle);
            }
            // The owner still holds this event, so it closes only after the signal.
            WaitForSingleObject(stop as HANDLE, INFINITE);
            CloseHandle(stop as HANDLE);
        });
        Self { id, stop }
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Threading::SetEvent(self.stop as HANDLE);
        }
    }
}

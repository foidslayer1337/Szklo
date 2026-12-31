//! Tabs: navigation state of the inactive ones and the strip in the title bar.
use super::*;
#[derive(Default)]
pub struct TabState {
    pub path: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    query: String,
    sort: usize,
    rev: bool,
    scroll: f32,
    selected: BTreeSet<PathBuf>,
}
impl TabState {
    pub fn open(path: PathBuf, downloads: &Path) -> Self {
        Self {
            sort: usize::from(path == downloads || path == Path::new(BIN)),
            path,
            ..Self::default()
        }
    }
}
impl App {
    pub fn tab_path(&self, n: usize) -> &Path {
        if n == self.active {
            &self.path
        } else {
            &self.tabs[n].path
        }
    }
    pub fn switch(&mut self, n: usize) {
        if n >= self.tabs.len() || n == self.active {
            return;
        }
        let (scroll, selected) = self
            .restore
            .take()
            .unwrap_or_else(|| (self.scroll.to, self.paths().into_iter().collect()));
        self.tabs[self.active] = TabState {
            path: std::mem::take(&mut self.path),
            back: std::mem::take(&mut self.back),
            forward: std::mem::take(&mut self.forward),
            query: std::mem::take(&mut self.query),
            sort: self.sort,
            rev: self.rev,
            scroll,
            selected,
        };
        let tab = std::mem::take(&mut self.tabs[n]);
        self.active = n;
        self.path = tab.path;
        self.back = tab.back;
        self.forward = tab.forward;
        self.query = tab.query;
        self.sort = tab.sort;
        self.rev = tab.rev;
        self.mode = None;
        self.found = false;
        self.pick = None;
        self.cut_search();
        self.load(true);
        self.restore = Some((tab.scroll, tab.selected));
    }
    pub fn add_tab(&mut self, path: PathBuf) {
        self.tabs.push(TabState::open(path, &self.downloads));
        self.switch(self.tabs.len() - 1)
    }
    pub unsafe fn close_tab(&mut self, n: usize) {
        if n >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            self.act(Close);
            return;
        }
        self.closed.push(self.tab_path(n).to_owned());
        if n == self.active {
            self.switch(if n + 1 == self.tabs.len() {
                n - 1
            } else {
                n + 1
            })
        }
        self.tabs.remove(n);
        if self.active > n {
            self.active -= 1
        }
    }
    pub fn cycle(&mut self, back: bool) {
        let len = self.tabs.len();
        self.switch((self.active + if back { len - 1 } else { 1 }) % len)
    }
    /// A running search for the old tab must not fire in the new one.
    fn cut_search(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                KillTimer(self.hwnd, 4);
            }
        }
    }
    pub fn tab_strip(&mut self, c: &mut Canvas, w: i32) {
        let space = w - LEFT - 130 - 60;
        let visible = self.tabs.len().min((space / 116).max(1) as usize);
        let overflow = visible < self.tabs.len();
        let width = ((space - if overflow { 64 } else { 0 }) / visible as i32).min(200);
        self.first = self
            .first
            .min(self.active)
            .max((self.active + 1).saturating_sub(visible))
            .min(self.tabs.len() - visible);
        let mut x = LEFT;
        if overflow {
            c.button([x, 9, 30, 32], Sym::Back, "", PrevTab, false);
            x += 32
        }
        // The highlight glides between tabs.
        let goal = (x + (self.active - self.first) as i32 * width) as f32;
        self.tab_x.to = goal;
        if self.tab_x.v < 0. || !self.smooth {
            self.tab_x.v = goal
        }
        let pill = [self.tab_x.v.round() as i32, 8, width - 4, 34];
        c.panel(pill, 17);
        c.rect(pill, 0x12ffffff, 17);
        for n in self.first..self.first + visible {
            let p = self.tab_path(n);
            let (sym, name) = (self.place_symbol(p), self.title(p));
            let b = [x, 8, width - 4, 34];
            let active = self.active == n;
            if self.drop_on == Some(Tab(n)) {
                c.rect(b, alpha(self.style.accent(), 50), 17)
            } else if !active && inside(b, c.mouse) {
                c.rect(b, 0x10ffffff, 17)
            }
            c.hits.push((b, Tab(n)));
            c.sym([x + 8, 8, 24, 34], sym, 15, DIM);
            c.txt(
                [x + 38, 8, width - 74, 34],
                &name,
                SMALL,
                if active { WHITE } else { DIM },
                0,
            );
            let close = [x + width - 33, 13, 24, 24];
            if active || inside(b, c.mouse) {
                if inside(close, c.mouse) {
                    c.rect(close, SEL, 12)
                }
                c.sym(close, Sym::Close, 13, DIM)
            }
            c.hits.push((close, CloseTab(n)));
            x += width
        }
        if overflow {
            c.button([x, 9, 30, 32], Sym::Next, "", NextTab, false);
            x += 32
        }
        c.button([x + 2, 9, 32, 32], Sym::Plus, "", NewTab, false);
    }
}

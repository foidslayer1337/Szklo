use super::*;
#[derive(Default)]
pub struct TabState {
    pub path: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    query: String,
    sort: usize,
    rev: bool,
    scroll: usize,
    selected: BTreeSet<PathBuf>,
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
            .unwrap_or_else(|| (self.scroll, self.paths().into_iter().collect()));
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
        self.searching = false;
        self.load();
        self.restore = Some((tab.scroll, tab.selected));
    }
    pub fn add_tab(&mut self, path: PathBuf) {
        self.tabs.push(TabState {
            sort: usize::from(path == self.downloads),
            path,
            ..Default::default()
        });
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
    pub fn tab_strip(&mut self, c: &mut Canvas, w: i32) {
        let space = w - 320;
        let visible = self.tabs.len().min((space / 126).max(1) as usize);
        let overflow = visible < self.tabs.len();
        let width = ((space - if overflow { 60 } else { 0 }) / visible as i32).min(212);
        self.first = self
            .first
            .min(self.active)
            .max((self.active + 1).saturating_sub(visible))
            .min(self.tabs.len() - visible);
        let mut x = 108;
        if overflow {
            c.button([x, 8, 30, 32], "\u{e76b}", "", PrevTab, false);
            x += 30
        }
        for n in self.first..self.first + visible {
            let p = self.tab_path(n);
            let home = p.as_os_str().is_empty();
            let name = if home {
                tr("Ten komputer", "This PC").into()
            } else if p == self.downloads {
                tr("Pobrane", "Downloads").into()
            } else {
                label(p)
            };
            let b = [x, 7, width - 4, 35];
            let active = self.active == n;
            if self.drop_on == Some(Tab(n)) {
                c.rect(b, SEL, 11)
            } else if active {
                c.glass(b, 11);
                c.rect([x + 17, 40, width - 38, 2], WHITE, 1)
            } else if inside(b, c.mouse) {
                c.rect(b, MID, 11)
            }
            c.hits.push((b, Tab(n)));
            c.txt(
                [x + 3, 7, 32, 35],
                if home { "\u{e770}" } else { "\u{e8b7}" },
                3,
                DIM,
                1,
            );
            c.txt(
                [x + 37, 7, width - 72, 35],
                &name,
                1,
                if active { WHITE } else { DIM },
                0,
            );
            let close = [x + width - 32, 12, 24, 24];
            if inside(close, c.mouse) {
                c.rect(close, SEL, 7)
            }
            c.txt(close, "\u{e711}", 5, DIM, 1);
            c.hits.push((close, CloseTab(n)));
            x += width
        }
        if overflow {
            c.button([x, 8, 30, 32], "\u{e76c}", "", NextTab, false);
            x += 30
        }
        c.button([x + 3, 8, 32, 32], "\u{e710}", "", NewTab, false);
    }
}

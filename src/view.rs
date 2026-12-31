//! Layout of the file list and drawing of the whole window.
use super::*;

/// Left edge of the content, right of the sidebar.
pub const LEFT: i32 = 236;
const ROW: i32 = 36;
#[derive(Clone, Copy)]
pub struct Line {
    pub y: i32,
    pub h: i32,
    /// First entry in `indices` and how many follow side by side.
    pub at: usize,
    pub count: usize,
    pub head: bool,
}
/// Positions of all rows in content coordinates.
#[derive(Default)]
pub struct Plan {
    key: (u64, i32, u8),
    pub lines: Vec<Line>,
    pub height: i32,
    pub cols: usize,
    /// Size of one entry.
    pub cell: (i32, i32),
}
impl Plan {
    /// Index of the first line that reaches below `y`.
    fn find(&self, y: i32) -> usize {
        self.lines.partition_point(|l| l.y + l.h <= y)
    }
    /// The line that holds an entry.
    fn line(&self, at: usize) -> Option<&Line> {
        let n = self
            .lines
            .partition_point(|l| l.at + l.count <= at && !(l.head && l.at == at));
        self.lines[n.min(self.lines.len())..]
            .iter()
            .find(|l| !l.head)
    }
}
impl App {
    pub fn grid(&self) -> bool {
        self.view > 0 || self.pc() && !self.found
    }
    /// Height where the first row starts.
    pub fn top(&self) -> i32 {
        if self.grid() {
            108
        } else {
            142
        }
    }
    pub fn right(&self, w: i32) -> i32 {
        if self.pane_open(w) {
            w - 308
        } else {
            w - 12
        }
    }
    /// The part of the window that shows files, including what shines through the bars.
    pub fn content(&self, w: i32, h: i32) -> Box4 {
        [LEFT - 6, 48, self.right(w) - LEFT + 12, h - 48]
    }
    /// Height that is free of bars.
    pub fn room(&self, _w: i32, h: i32) -> f32 {
        (h - self.top() - 66).max(40) as f32
    }
    pub fn limit(&self, w: i32, h: i32) -> f32 {
        (self.plan.height as f32 - self.room(w, h)).max(0.)
    }
    pub fn track(&self, w: i32, h: i32) -> Box4 {
        let top = self.top();
        [self.right(w) - 2, top, 10, h - top - 14]
    }
    pub fn arrange(&mut self, w: i32) {
        let width = self.right(w) - LEFT - 8;
        let pc = self.pc() && !self.found;
        let kind = if pc { 9 } else { self.view };
        let key = (self.version, width, kind);
        if self.plan.key == key {
            return;
        }
        let (cw, ch) = match kind {
            9 => (268, 96),
            1 => (112, 116),
            2 => (152, 162),
            3 => (212, 226),
            _ => (width, ROW),
        };
        let cols = ((width + cw / 4) / cw).max(1) as usize;
        let mut plan = Plan {
            key,
            lines: std::mem::take(&mut self.plan.lines),
            height: 0,
            cols,
            cell: (width / cols as i32, ch),
        };
        plan.lines.clear();
        let days = self.grouped();
        let mut at = 0;
        while at < self.indices.len() {
            let mut end = self.indices.len();
            if days {
                let this = day(&self.items[self.indices[at]]);
                end = at
                    + self.indices[at..]
                        .iter()
                        .take_while(|&&n| day(&self.items[n]) == this)
                        .count();
                plan.lines.push(Line {
                    y: plan.height,
                    h: 38,
                    at,
                    count: 0,
                    head: true,
                });
                plan.height += 38
            }
            while at < end {
                let count = cols.min(end - at);
                plan.lines.push(Line {
                    y: plan.height,
                    h: ch,
                    at,
                    count,
                    head: false,
                });
                plan.height += ch;
                at += count
            }
        }
        self.plan = plan
    }
    /// Position of an entry of `indices` in content coordinates.
    fn cell(&self, at: usize) -> Option<Box4> {
        let l = self.plan.line(at)?;
        let (w, _) = self.plan.cell;
        Some([LEFT + (at - l.at) as i32 * w, l.y, w, l.h])
    }
    /// Position of an item in the window.
    pub fn spot(&self, n: usize) -> Option<Box4> {
        let [x, y, w, h] = self.cell(self.indices.binary_search(&n).ok()?)?;
        Some([x, y + self.top() - self.scroll.v.round() as i32, w, h])
    }
    /// Scroll just enough to show an item.
    pub fn reveal(&mut self, n: usize, h: i32) {
        let Some([_, y, _, len]) = self
            .indices
            .binary_search(&n)
            .ok()
            .and_then(|at| self.cell(at))
        else {
            return;
        };
        let w = self.size.0;
        let room = self.room(w, h);
        let to = self
            .scroll
            .to
            .min(y as f32)
            .max((y + len) as f32 - room)
            .clamp(0., self.limit(w, h));
        self.scroll.to = to;
        if !self.smooth {
            self.scroll.v = to
        }
    }
    /// The entry some lines away. A distance above one line counts in pixels.
    pub fn step(&self, at: usize, by: f32) -> usize {
        let lines = &self.plan.lines;
        let Some(l) = self.plan.line(at) else {
            return at;
        };
        let col = at - l.at;
        let from = lines.partition_point(|v| v.y < l.y);
        let far = by.abs() > 1.;
        let hit = if by < 0. {
            lines[..from]
                .iter()
                .rev()
                .filter(|v| !v.head)
                .find(|v| !far || ((l.y - v.y) as f32) >= -by)
                .or(lines.iter().find(|v| !v.head && far))
        } else {
            lines[from + 1..]
                .iter()
                .filter(|v| !v.head)
                .find(|v| !far || ((v.y - l.y) as f32) >= by)
                .or(lines.last().filter(|_| far))
        };
        hit.map_or(at, |v| v.at + col.min(v.count - 1))
    }
    /// True where the pointer is on the icon or name of a row, not on the empty part.
    pub fn on_name(&self, n: usize) -> bool {
        let Some([x, ..]) = self.spot(n) else {
            return false;
        };
        if self.grid() {
            return true;
        }
        let name = self.items[n].name.chars().count() as i32 * 8 + 56;
        self.mouse.0 < x + name
    }
    /// Select everything the selection box touches.
    pub fn mark(&mut self) {
        let Some((start, base)) = &self.band else {
            return;
        };
        let y = self.mouse.1 + self.scroll.v as i32;
        let top = self.top();
        let (a, b) = (start.0.min(self.mouse.0), start.0.max(self.mouse.0));
        let (c, d) = (start.1.min(y) - top, start.1.max(y) - top);
        if b - a < 4 && d - c < 4 {
            return;
        }
        let mut sel = base.clone();
        let (w, _) = self.plan.cell;
        for l in &self.plan.lines[self.plan.find(c)..] {
            if l.y > d {
                break;
            }
            for k in 0..l.count {
                let x = LEFT + k as i32 * w;
                if x < b && x + w > a {
                    sel.insert(self.indices[l.at + k]);
                }
            }
        }
        if let Some(&n) = sel.first() {
            self.anchor = n;
            self.focus = n
        }
        self.sel = sel
    }
    pub fn title(&self, p: &Path) -> String {
        if p.as_os_str().is_empty() {
            return tr("Ten komputer", "This PC").into();
        }
        if p == Path::new(BIN) {
            return tr("Kosz", "Recycle Bin").into();
        }
        if *p == self.downloads {
            return tr("Pobrane", "Downloads").into();
        }
        let name = label(p);
        if self.pins.iter().any(|d| d == p) {
            return match name.as_str() {
                "Desktop" => tr("Pulpit", "Desktop").into(),
                "Pictures" => tr("Obrazy", "Pictures").into(),
                "Documents" => tr("Dokumenty", "Documents").into(),
                "Videos" => tr("Wideo", "Videos").into(),
                "Music" => tr("Muzyka", "Music").into(),
                _ => name,
            };
        }
        name.trim_end_matches('\\').into()
    }
    pub fn place_symbol(&self, p: &Path) -> Sym {
        if p.as_os_str().is_empty() {
            return Sym::Pc;
        }
        if p == Path::new(BIN) {
            return Sym::Trash;
        }
        if *p == self.downloads {
            return Sym::Download;
        }
        if p.parent().is_none() {
            return Sym::Drive;
        }
        match label(p).as_str() {
            "Desktop" | "Pulpit" => Sym::Desktop,
            "Pictures" | "Obrazy" => Sym::Image,
            "Documents" | "Dokumenty" => Sym::File,
            "Videos" | "Wideo" => Sym::Video,
            "Music" | "Muzyka" => Sym::Music,
            _ => Sym::Folder,
        }
    }

    pub fn render(&mut self, c: &mut Canvas, w: i32, h: i32) {
        self.size = (w, h);
        self.arrange(w);
        let limit = self.limit(w, h);
        self.scroll.to = self.scroll.to.clamp(0., limit);
        self.scroll.v = self.scroll.v.clamp(0., limit);
        let mouse = c.mouse;
        let covered = self.menu.is_some() || self.dialog.is_some();
        if covered {
            c.mouse = (-1, -1)
        }
        self.files(c, w, h);
        self.toolbar(c, w);
        self.status(c, w, h);
        self.tab_strip(c, w);
        self.caption(c, w);
        self.sidebar(c, h);
        if self.pane_open(w) {
            self.draw_pane(c, [w - 298, 52, 286, h - 64])
        }
        if covered {
            c.hits.clear();
            c.mouse = mouse;
            c.alpha = (self.pop.v * 256.) as u32;
            if self.menu.is_some() {
                self.draw_menu(c, w, h)
            } else {
                self.draw_dialog(c, w, h)
            }
            c.alpha = 256
        }
        self.thumbs.flush();
        self.follow(w)
    }
    fn files(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let area = self.content(w, h);
        if c.skip(area) {
            // Clicks still need the rows.
            self.rows(c, h, true);
            return;
        }
        let clip = c.limit(area);
        if self.drop_on == Some(Address) {
            let [x, _, bw, _] = area;
            let t = self.top() - 6;
            c.rect([x, t, bw, h - t - 8], alpha(self.style.accent(), 14), 16)
        }
        c.alpha = (self.enter.v * 256.) as u32;
        self.rows(c, h, false);
        c.alpha = 256;
        c.dy = 0;
        if self.indices.is_empty() {
            self.vacant(c, w, h)
        }
        if let Some((start, _)) = &self.band {
            let y = start.1 - self.scroll.v as i32;
            let (mx, my) = self.mouse;
            let b = [
                start.0.min(mx),
                y.min(my),
                (start.0 - mx).abs(),
                (y - my).abs(),
            ];
            if b[2] > 3 || b[3] > 3 {
                c.rect(b, alpha(self.style.accent(), 24), 5);
                c.rim(b, 5, 0.9)
            }
        }
        // Rows melt away on their way under the bars.
        let [x, y, bw, _] = area;
        c.wipe([x, y, bw, 2]);
        c.dissolve([x, y + 2, bw, self.top() - y - 6]);
        c.restore(clip)
    }
    fn vacant(&self, c: &mut Canvas, w: i32, h: i32) {
        let (x, bw) = (LEFT, self.right(w) - LEFT);
        let y = (self.top() + h - 60) / 2;
        if let Some(t) = self.loading {
            // Most folders arrive at once. A flash of text would only distract.
            if t.elapsed().as_millis() > 180 {
                let text = if self.found {
                    tr("Szukam w podfolderach…", "Searching subfolders…")
                } else {
                    tr("Wczytywanie…", "Loading…")
                };
                c.txt([x, y - 15, bw, 30], text, BODY, DIM, 1)
            }
            return;
        }
        let search = !self.query.is_empty();
        let (sym, text) = if search {
            (
                Sym::Search,
                tr("Brak pasujących elementów", "No matching items"),
            )
        } else if self.bin() {
            (
                Sym::Trash,
                tr("Kosz jest pusty", "The Recycle Bin is empty"),
            )
        } else {
            (
                Sym::Folder,
                tr("Ten folder jest pusty", "This folder is empty"),
            )
        };
        c.sym([x, y - 70, bw, 56], sym, 46, FAINT);
        c.txt([x, y - 6, bw, 28], text, BODY, DIM, 1);
        if search && !self.deep && !self.bin() {
            let b = [x + bw / 2 - 110, y + 34, 220, 36];
            c.panel(b, 18);
            if inside(b, c.mouse) {
                c.rect(b, MID, 18)
            }
            let text = tr("Szukaj w podfolderach", "Search subfolders");
            c.txt(b, text, BODY, WHITE, 1);
            c.hits.push((b, Deep))
        }
    }
    fn rows(&mut self, c: &mut Canvas, h: i32, only_hits: bool) {
        let top = self.top();
        let slide = ((1. - self.enter.v) * 10.) as i32;
        let shift = self.scroll.v.round() as i32 - slide;
        c.dy = -(self.scroll.v * c.s).round() as i32 + c.px(slide);
        let (cell, _) = self.plan.cell;
        let grid = self.grid();
        let pc = self.pc() && !self.found;
        let first = self.plan.find(shift - top + 44);
        // A row below a bar must not react to the pointer.
        let mouse = if inside(self.bar, c.mouse) || c.mouse.1 < top - 4 || self.band.is_some() {
            (-1, -1)
        } else {
            c.mouse
        };
        let accent = self.style.accent();
        let mut n = first;
        while let Some(&l) = self.plan.lines.get(n) {
            n += 1;
            let y = l.y + top;
            if y - shift > h {
                break;
            }
            if l.head {
                if !only_hits {
                    let text = group(&self.items[self.indices[l.at]]);
                    c.txt([LEFT + 10, y + 6, 300, 30], &text, BOLD, WHITE, 0)
                }
                continue;
            }
            for k in 0..l.count {
                let id = self.indices[l.at + k];
                let b = if grid {
                    [LEFT + k as i32 * cell + 4, y + 4, cell - 8, l.h - 8]
                } else {
                    [LEFT, y + 1, cell, l.h - 2]
                };
                let seen = [b[0], b[1] - shift, b[2], b[3]];
                let cut = (top - 4 - seen[1]).max(0);
                if cut < seen[3] {
                    let hit = [seen[0], seen[1] + cut, seen[2], seen[3] - cut];
                    c.hits.push((hit, Row(id)))
                }
                if only_hits || c.skip(b) {
                    continue;
                }
                let round = if grid { 14 } else { 10 };
                if self.drop_on == Some(Row(id)) {
                    c.rect(b, alpha(accent, 48), round)
                } else if self.sel.contains(&id) {
                    c.fade2(b, alpha(accent, 40), alpha(accent, 28), round);
                    if self.style.mode == 0 {
                        c.rim(b, round, 0.4)
                    }
                } else if inside(seen, mouse) {
                    c.rect(b, MID, round)
                } else if id == self.focus && !self.sel.is_empty() && down_now(17) {
                    c.rim(b, round, 0.8)
                }
                if pc {
                    self.drive_card(c, id, b)
                } else if grid {
                    self.tile(c, id, b)
                } else {
                    self.detail(c, id, b)
                }
            }
        }
        c.dy = 0
    }
    fn drive_card(&mut self, c: &mut Canvas, id: usize, b: Box4) {
        let [x, y, w, _] = b;
        if self.style.mode == 0 {
            c.panel(b, 14)
        }
        self.face(c, id, [x + 14, y + 18, 46, 46], 0);
        let i = &self.items[id];
        c.txt([x + 74, y + 12, w - 88, 24], &i.name, BODY, WHITE, 0);
        let Some((free, all)) = i.space else {
            let text = tr("Niedostępny", "Unavailable");
            c.txt([x + 74, y + 38, w - 88, 24], text, SMALL, DIM, 0);
            return;
        };
        gauge(
            c,
            [x + 74, y + 42, w - 90, 7],
            free,
            all,
            self.style.accent(),
        );
        let text = format!(
            "{} {} {}",
            bytes(free),
            tr("wolne z", "free of"),
            bytes(all)
        );
        c.txt([x + 74, y + 54, w - 88, 22], &text, SMALL, DIM, 0)
    }
    fn tile(&mut self, c: &mut Canvas, id: usize, b: Box4) {
        let [x, y, w, h] = b;
        let side = h - 52;
        self.face(c, id, [x + 8, y + 8, w - 16, side], 9);
        let line = [x + 6, y + side + 13, w - 12, 36];
        if self.mode == Some(Rename) && self.sel.contains(&id) {
            self.name_field(c, [line[0], line[1], line[2], 28]);
            return;
        }
        let i = &self.items[id];
        let col = if i.hidden || self.cut.contains(&i.path) {
            DIM
        } else {
            WHITE
        };
        c.wrap(line, &i.name, SMALL, col)
    }
    fn name_field(&self, c: &mut Canvas, b: Box4) {
        c.rect(b, 0xe6121419, 8);
        c.rim(b, 8, 0.9);
        let inner = [b[0] + 8, b[1], b[2] - 16, b[3]];
        self.field.draw(c, inner, BODY, self.style.accent());
        c.hits.push((
            [b[0], b[1] - self.scroll.v.round() as i32, b[2], b[3]],
            Caret,
        ))
    }
    /// Left edge and width of the columns: type or location, date, size.
    fn columns(&self, w: i32) -> [(i32, i32); 3] {
        let r = self.right(w) - 8;
        let wide = r - LEFT;
        let place = if self.found || self.bin() {
            (wide * 30 / 100).clamp(110, 380)
        } else if wide < 520 {
            0
        } else {
            84
        };
        let date = if wide < 430 { 0 } else { 136 };
        [
            (r - 104 - date - place, place - 12),
            (r - 104 - date, date),
            (r - 104, 92),
        ]
    }
    fn detail(&mut self, c: &mut Canvas, id: usize, b: Box4) {
        let [x, y, _, h] = b;
        self.face(c, id, [x + 11, y + (h - 23) / 2, 23, 23], 0);
        let [kind, date, size] = self.columns(self.size.0);
        let name = [x + 46, y, kind.0 - x - 58, h];
        if self.mode == Some(Rename) && self.sel.contains(&id) {
            self.name_field(c, [name[0] - 8, y + 2, name[2].min(460), h - 4]);
            return;
        }
        let i = &self.items[id];
        let faded = i.hidden || self.cut.contains(&i.path);
        c.txt(name, &i.name, BODY, if faded { DIM } else { WHITE }, 0);
        let text = match &i.place {
            Some(p) if p.is_empty() => "·".into(),
            Some(p) => p.clone(),
            None => peek::kind_name(i),
        };
        c.txt([kind.0, y, kind.1, h], &text, SMALL, DIM, 0);
        if let Some(d) = i.date {
            let text = d.format("%d.%m.%Y  %H:%M").to_string();
            c.txt([date.0, y, date.1, h], &text, SMALL, DIM, 0)
        }
        if let Some(s) = i.size {
            c.txt([size.0, y, size.1, h], &bytes(s), SMALL, 0xd8f5f6f8, 2)
        }
    }
    fn toolbar(&mut self, c: &mut Canvas, w: i32) {
        let right = self.right(w);
        let y = 52;
        // Navigation
        let b = [LEFT, y, 118, 40];
        c.lens(b, 20, Glass::BAR);
        for (n, (sym, a, on)) in [
            (Sym::Back, Back, !self.back.is_empty()),
            (Sym::Next, Forward, !self.forward.is_empty()),
            (Sym::Up, Up, !self.pc()),
        ]
        .into_iter()
        .enumerate()
        {
            let b = [LEFT + 4 + 37 * n as i32, y + 3, 36, 34];
            if self.drop_on == Some(a) {
                c.rect(b, alpha(self.style.accent(), 50), 17)
            } else if on && inside(b, c.mouse) {
                c.rect(b, SEL, 17)
            }
            c.sym(b, sym, 18, if on { WHITE } else { 0x48f0f2f8 });
            c.hits.push((b, a))
        }
        // Commands
        let tools = [right - 158, y, 158, 40];
        c.lens(tools, 20, Glass::BAR);
        for (n, (sym, a, on)) in [
            (Sym::Plus, NewMenu, false),
            (
                if self.grid() { Sym::Grid } else { Sym::List },
                ViewMenu,
                false,
            ),
            (Sym::Pane, Pane, self.pane),
            (Sym::More, Menu, false),
        ]
        .into_iter()
        .enumerate()
        {
            let b = [tools[0] + 5 + 37 * n as i32, y + 3, 36, 34];
            if on || inside(b, c.mouse) {
                c.rect(b, if on { SEL } else { MID }, 17)
            }
            c.sym(b, sym, 18, WHITE);
            c.hits.push((b, a))
        }
        // Search
        let busy = self.mode == Some(Search) || !self.query.is_empty();
        let room = tools[0] - LEFT - 118;
        let sw = if busy {
            room * 45 / 100
        } else {
            room * 30 / 100
        }
        .clamp(120, 320);
        let sb = [tools[0] - 8 - sw, y, sw, 40];
        c.lens(sb, 20, Glass::BAR);
        c.hits.push((sb, Search));
        c.sym([sb[0] + 6, y, 32, 40], Sym::Search, 17, DIM);
        let extra = if busy { 66 } else { 8 };
        let line = [sb[0] + 40, y + 2, sw - 44 - extra, 36];
        if self.mode == Some(Search) {
            self.field.draw(c, line, BODY, self.style.accent());
            c.hits.push((line, Caret))
        } else if self.query.is_empty() {
            c.txt(line, tr("Szukaj", "Search"), BODY, DIM, 0)
        } else {
            c.txt(line, &self.query, BODY, WHITE, 0)
        }
        if busy {
            let b = [sb[0] + sw - 68, y + 5, 30, 30];
            if self.deep {
                c.rect(b, alpha(self.style.accent(), 60), 15)
            }
            c.button(b, Sym::Tree, "", Deep, false);
            c.button(
                [sb[0] + sw - 36, y + 5, 30, 30],
                Sym::Close,
                "",
                ClearSearch,
                false,
            )
        }
        // Path
        let ab = [LEFT + 126, y, sb[0] - 8 - LEFT - 126, 40];
        c.lens(ab, 20, Glass::BAR);
        if self.drop_on == Some(Address) {
            c.rect(ab, alpha(self.style.accent(), 34), 20)
        }
        c.hits.push((ab, Address));
        if self.mode == Some(Address) {
            let line = [ab[0] + 16, y + 2, ab[2] - 30, 36];
            self.field.draw(c, line, BODY, self.style.accent());
            c.hits.push((line, Caret))
        } else {
            self.trail(c, ab)
        }
        if self.grid() {
            return;
        }
        // Column titles
        let [kind, date, size] = self.columns(w);
        let y = 102;
        c.lens([LEFT, y, right - LEFT, 30], 15, Glass::BAR);
        let place = if self.found {
            tr("Folder", "Folder")
        } else if self.bin() {
            tr("Skąd", "From")
        } else {
            tr("Typ", "Type")
        };
        let when = if self.bin() {
            tr("Usunięto", "Deleted")
        } else {
            tr("Zmieniono", "Modified")
        };
        for (x, bw, title, n) in [
            (LEFT + 16, kind.0 - LEFT - 28, tr("Nazwa", "Name"), 0),
            (kind.0, kind.1, place, 3),
            (date.0, date.1, when, 1),
            (size.0, size.1, tr("Rozmiar", "Size"), 2),
        ] {
            if bw <= 0 {
                continue;
            }
            let b = [x - 8, y + 2, bw + 12, 26];
            let on = self.sort == n;
            if inside(b, c.mouse) {
                c.rect(b, MID, 13)
            }
            let up = self.rev ^ (n == 1 || n == 2);
            let text = match (on, up) {
                (false, _) => title.to_owned(),
                (_, true) => format!("{title}  ↓"),
                _ => format!("{title}  ↑"),
            };
            let col = if on { WHITE } else { DIM };
            c.txt(
                [x, y, bw, 30],
                &text,
                SMALL,
                col,
                if n == 2 { 2 } else { 0 },
            );
            c.hits.push((b, Sort(n)))
        }
    }
    /// Clickable parts of the current path, as many as fit from the right.
    fn trail(&self, c: &mut Canvas, [x, y, w, _]: Box4) {
        let mut end = x + w - 44;
        c.button([end + 6, y + 4, 32, 32], Sym::Refresh, "", Refresh, false);
        let parts = self.crumbs();
        let mut list: Vec<(usize, String, i32)> = parts
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let name = if n == 0 { String::new() } else { self.title(p) };
                (n, name)
            })
            .map(|(n, name)| {
                let len = if n == 0 {
                    34
                } else {
                    (c.measure(&name, BODY) + 18).min(220)
                };
                (n, name, len)
            })
            .collect();
        if parts.len() == 1 {
            list[0].1 = self.title(&self.path);
            list[0].2 = w - 60
        }
        let room = end - x - 8;
        let gap = 14;
        let mut first = list.len() - 1;
        let mut used = list[first].2;
        while first > 0 && used + gap + list[first - 1].2 + 34 + gap <= room.max(0)
            || first == 1 && used + gap + 34 <= room
        {
            first -= 1;
            used += gap + list[first].2
        }
        let mut at = x + 6;
        if first > 0 {
            // The start stays reachable even when the middle does not fit.
            list.splice(0..first, [(0, String::new(), 34)]);
        }
        end -= 2;
        let last = list.len() - 1;
        for (k, (n, name, len)) in list.into_iter().enumerate() {
            let len = len.min(end - at);
            if len < 20 {
                break;
            }
            let b = [at, y + 5, len, 30];
            if self.drop_on == Some(Crumb(n)) {
                c.rect(b, alpha(self.style.accent(), 50), 15)
            } else if inside(b, c.mouse) {
                c.rect(b, MID, 15)
            }
            let strong = if k == last { WHITE } else { DIM };
            if n == 0 {
                let sym = if self.bin() { Sym::Trash } else { Sym::Pc };
                c.sym([at + 1, y, 32, 40], sym, 18, strong);
                c.txt([at + 38, y, len - 40, 40], &name, BODY, WHITE, 0)
            } else {
                c.txt([at + 9, y, len - 14, 40], &name, BODY, strong, 0)
            }
            c.hits
                .push((b, if parts.len() == 1 { Address } else { Crumb(n) }));
            at += len;
            if k < last {
                c.sym([at, y, gap, 40], Sym::Next, 11, FAINT);
                at += gap
            }
        }
    }
    /// The bar below the list: counts, messages and quick actions.
    fn status(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let some = self.sel.len();
        let mut tools: Vec<(Sym, Act)> = vec![];
        let mut word = None;
        let text = if self.busy {
            tools.push((Sym::Close, Stop));
            match self.percent {
                0 => tr("Trwa operacja na plikach…", "Working on files…").into(),
                n => format!("{}  {n}%", tr("Pracuję…", "Working…")),
            }
        } else if !self.note.is_empty() {
            if self.offer {
                word = Some((tr("Cofnij", "Undo"), Undo))
            }
            tools.push((Sym::Close, Dismiss));
            self.note.clone()
        } else if some == 0 {
            let n = self.indices.len();
            let mut s = format!("{}: {n}", tr("Elementy", "Items"));
            let free = self
                .drives
                .iter()
                .find(|d| self.real() && self.path.starts_with(&d.path))
                .and_then(|d| d.space);
            if let Some((free, _)) = free {
                s += &format!("     {} {}", tr("wolne", "free"), bytes(free))
            }
            if self.loading.is_some() && self.found {
                s += tr("     szukam…", "     searching…")
            }
            if self.bin() && n > 0 {
                word = Some((tr("Opróżnij", "Empty"), EmptyBin))
            }
            s
        } else {
            if self.bin() {
                tools = vec![(Sym::Undo, Restore), (Sym::Trash, Erase)]
            } else if self.real() {
                tools = vec![
                    (Sym::Cut, Cut),
                    (Sym::Copy, Copy),
                    (Sym::Rename, Rename),
                    (Sym::Zip, Zip),
                    (Sym::Eye, Peek),
                    (Sym::Trash, Delete),
                ]
            }
            let mut sum = 0;
            let mut known = true;
            for &n in &self.sel {
                match self.items.get(n).and_then(|i| i.size) {
                    Some(s) => sum += s,
                    None => known = false,
                }
            }
            let mut s = format!(
                "{}: {some} {} {}",
                tr("Zaznaczone", "Selected"),
                tr("z", "of"),
                self.indices.len()
            );
            if known {
                s += &format!("     {}", bytes(sum))
            }
            s
        };
        let right = self.right(w);
        let mut need = c.measure(&text, SMALL) + 36 + tools.len() as i32 * 36;
        let word_w = word.map_or(0, |(s, _)| c.measure(s, BOLD) + 24);
        need += word_w;
        let need = need.clamp(120, right - LEFT - 20);
        self.bar_w.to = need as f32;
        if !self.smooth || self.bar_w.v == 0. {
            self.bar_w.v = need as f32
        }
        let bw = self.bar_w.v.round() as i32 & !1;
        let b = [(LEFT + right - bw) / 2, h - 54, bw, 40];
        self.bar = b;
        c.lens(b, 20, Glass::BAR);
        let clip = c.limit([b[0] + 6, b[1], bw - 12, 40]);
        let mut x = b[0] + bw - 5 - tools.len() as i32 * 36;
        c.txt(
            [b[0] + 18, b[1], x - word_w - b[0] - 22, 40],
            &text,
            SMALL,
            WHITE,
            0,
        );
        c.hits.push((b, Idle));
        if let Some((s, a)) = word {
            let b = [x - word_w, b[1] + 5, word_w - 4, 30];
            if inside(b, c.mouse) {
                c.rect(b, MID, 15)
            }
            c.txt(b, s, BOLD, light(self.style.accent()), 1);
            c.hits.push((b, a))
        }
        for (sym, a) in tools {
            c.button([x, b[1] + 4, 34, 32], sym, "", a, false);
            x += 36
        }
        c.restore(clip);
        self.scrollbar(c, w, h)
    }
    fn scrollbar(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let limit = self.limit(w, h);
        if limit <= 0. {
            return;
        }
        let t = self.track(w, h);
        let share = self.room(w, h) / self.plan.height as f32;
        let len = ((t[3] as f32 * share) as i32).clamp(30, t[3]);
        let y = t[1] + ((t[3] - len) as f32 * self.scroll.v / limit) as i32;
        let hot = self.drag || inside(t, c.mouse);
        let (x, bw) = if hot { (t[0] + 2, 7) } else { (t[0] + 5, 4) };
        c.rect(
            [x, y, bw, len],
            if hot { 0xb0ffffff } else { 0x60ffffff },
            bw / 2,
        );
        c.hits.push((t, Scroll))
    }
    fn caption(&mut self, c: &mut Canvas, w: i32) {
        let big = unsafe { IsZoomed(self.hwnd) } != 0;
        for (n, (sym, a)) in [
            (Sym::Min, Min),
            (if big { Sym::Restored } else { Sym::Max }, Max),
            (Sym::Close, Close),
        ]
        .into_iter()
        .enumerate()
        {
            let b = [w - 130 + n as i32 * 40, 8, 38, 32];
            if inside(b, c.mouse) {
                c.rect(b, if a == Close { 0xd8e5484d } else { MID }, 12)
            }
            c.hits.push((b, a));
            c.sym(b, sym, 15, WHITE)
        }
    }
    fn sidebar(&mut self, c: &mut Canvas, h: i32) {
        let b = [10, 10, 214, h - 20];
        if !c.skip(b) {
            c.panel(b, 20);
            c.art(0, 22, 19, 26, 256);
            c.txt([56, 12, 140, 40], "Szkło", BOLD, WHITE, 0);
        }
        let accent = self.style.accent();
        let list = [10, 58, 214, h - 58 - 62];
        let total = 192 + self.pins.len() as i32 * 36 + self.drives.len() as i32 * 44;
        self.side = self.side.clamp(0, (total - list[3]).max(0));
        let clip = c.limit(list);
        let mut y = list[1] - self.side;
        let row = |c: &mut Canvas, y: i32, sym, name: &str, a: Act, on: bool, h: i32| {
            let b = [18, y, 198, h];
            if b[1] + b[3] <= list[1] || b[1] >= list[1] + list[3] {
                return;
            }
            let hits = c.hits.len();
            c.button([18, y, 198, 34], sym, name, a, on);
            // Only the visible part can be clicked.
            c.hits.truncate(hits);
            let t = y.max(list[1]);
            c.hits
                .push(([18, t, 198, (y + h).min(list[1] + list[3]) - t], a))
        };
        let drop = self.drop_on;
        row(
            c,
            y,
            Sym::Pc,
            tr("Ten komputer", "This PC"),
            Computer,
            self.pc(),
            34,
        );
        y += 44;
        let head = tr("Szybki dostęp", "Quick access");
        c.txt([28, y, 166, 28], head, SMALL, FAINT, 0);
        y += 32;
        for (n, p) in self.pins.iter().enumerate() {
            if drop == Some(Pin(n)) {
                c.rect([18, y, 198, 34], alpha(accent, 50), 11)
            }
            let (sym, name) = (self.place_symbol(p), self.title(p));
            row(c, y, sym, &name, Pin(n), *p == self.path, 34);
            y += 36
        }
        y += 8;
        c.txt([28, y, 166, 28], tr("Dyski", "Drives"), SMALL, FAINT, 0);
        y += 32;
        for (n, d) in self.drives.iter().enumerate() {
            if drop == Some(Drive(n)) {
                c.rect([18, y, 198, 34], alpha(accent, 50), 11)
            }
            row(c, y, Sym::Drive, &d.name, Drive(n), d.path == self.path, 42);
            if let Some((free, all)) = d.space {
                gauge(c, [58, y + 34, 148, 4], free, all, accent)
            }
            y += 44
        }
        y += 4;
        row(
            c,
            y,
            Sym::Trash,
            tr("Kosz", "Recycle Bin"),
            Bin,
            self.bin(),
            34,
        );
        c.restore(clip);
        c.rect([24, h - 60, 186, 1], LINE, 0);
        c.button(
            [18, h - 52, 198, 34],
            Sym::Sliders,
            tr("Wygląd", "Appearance"),
            Settings,
            self.dialog == Some(Settings),
        )
    }
    /// A floating sheet over the dimmed window. Clicks beside it close it.
    pub fn sheet(&self, c: &mut Canvas, b: Box4, r: i32) {
        let (w, h) = self.size;
        c.rect([0, 0, w + 1, h + 1], 0x5c000000, 0);
        let inset = ((1. - self.pop.v) * 12.) as i32;
        let [x, y, bw, bh] = b;
        c.lens(
            [x + inset, y + inset, bw - 2 * inset, bh - 2 * inset],
            r,
            Glass::SHEET,
        );
        c.hits.push(([0, 0, w + 1, h + 1], Cancel));
        c.hits.push((b, Empty))
    }
    fn draw_dialog(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let Some(a) = self.dialog else {
            return;
        };
        match a {
            OpenWith => {
                if let Some(p) = self.chooser.take() {
                    p.draw(self, c, w, h);
                    self.chooser = Some(p)
                }
                return;
            }
            Settings => return self.settings(c, w, h),
            Peek => return self.quick_look(c, w, h),
            _ => (),
        }
        let props = a == Props;
        let height = if props {
            128 + 30 * self.facts.len() as i32
        } else {
            204
        };
        let bw = 480;
        let (x, y) = ((w - bw) / 2, (h - height) / 2);
        self.sheet(c, [x, y, bw, height], 24);
        let title = match a {
            Props => tr("Właściwości", "Properties"),
            Delete => tr("Przenieść do Kosza?", "Move to the Recycle Bin?"),
            Erase => tr("Usunąć na stałe?", "Delete permanently?"),
            EmptyBin => tr("Opróżnić Kosz?", "Empty the Recycle Bin?"),
            _ => tr("Zmień nazwy", "Rename all"),
        };
        c.txt([x + 26, y + 16, bw - 52, 36], title, TITLE, WHITE, 0);
        let accent = self.style.accent();
        let foot = y + height - 54;
        if props {
            for (k, (key, value)) in self.facts.iter().enumerate() {
                let top = y + 60 + 30 * k as i32;
                c.txt([x + 26, top, 116, 28], key, SMALL, DIM, 0);
                c.txt([x + 146, top, bw - 172, 28], value, BODY, WHITE, 0)
            }
            if self.real() || self.pc() {
                let b = [x + 22, foot, 176, 36];
                if inside(b, c.mouse) {
                    c.rect(b, MID, 18)
                }
                c.txt(b, tr("Pełne właściwości", "All properties"), BODY, DIM, 1);
                c.hits.push((b, Sheet))
            }
            c.pill(
                [x + bw - 136, foot, 112, 36],
                "OK",
                Cancel,
                alpha(accent, 78),
            );
            return;
        }
        let danger = matches!(a, Erase | EmptyBin);
        if a == Rename {
            let b = [x + 24, y + 62, bw - 48, 38];
            c.rect(b, 0x66000000, 12);
            c.rim(b, 12, 0.5);
            let inner = [b[0] + 12, b[1], b[2] - 24, b[3]];
            self.field.draw(c, inner, BODY, accent);
            c.hits.push((b, Caret));
            if let Some((_, to)) = ops::numbered(&self.paths(), &self.field.text).first() {
                let text = format!("{}  {}", tr("Pierwszy plik:", "First file:"), label(to));
                c.txt([x + 28, y + 106, bw - 56, 26], &text, SMALL, DIM, 0)
            }
        } else {
            let count = if a == EmptyBin {
                self.items.len()
            } else {
                self.sel.len()
            };
            let name = self
                .chosen()
                .filter(|_| a != EmptyBin)
                .map(|i| i.name.clone())
                .unwrap_or_else(|| format!("{}: {count}", tr("Elementy", "Items")));
            c.txt([x + 26, y + 60, bw - 52, 28], &name, BODY, WHITE, 0);
            let text = if danger {
                tr("Tego nie da się cofnąć.", "This cannot be undone.")
            } else {
                tr(
                    "Możesz to cofnąć: Ctrl+Z.",
                    "You can undo this with Ctrl+Z.",
                )
            };
            c.txt([x + 26, y + 90, bw - 52, 26], text, SMALL, DIM, 0)
        }
        let b = [x + bw - 270, foot, 118, 36];
        c.rect(b, if inside(b, c.mouse) { SEL } else { MID }, 18);
        c.txt(b, tr("Anuluj", "Cancel"), BODY, WHITE, 1);
        c.hits.push((b, Cancel));
        let (name, col) = match a {
            Delete => (tr("Do Kosza", "Recycle"), alpha(accent, 78)),
            Rename => (tr("Zmień", "Rename"), alpha(accent, 78)),
            EmptyBin => (tr("Opróżnij", "Empty"), 0xd0d93a40),
            _ => (tr("Usuń", "Delete"), 0xd0d93a40),
        };
        c.pill([x + bw - 142, foot, 118, 36], name, Confirm, col)
    }
}
/// Used space as a bar that turns red when the drive is nearly full.
fn gauge(c: &mut Canvas, [x, y, w, h]: Box4, free: u64, all: u64, accent: Col) {
    let used = 1. - free as f64 / all.max(1) as f64;
    c.rect([x, y, w, h], 0x26ffffff, h / 2);
    let col = if used > 0.92 { DANGER } else { accent };
    let len = ((w as f64 * used) as i32).clamp(h, w);
    c.rect([x, y, len, h], col, h / 2)
}
fn down_now(k: i32) -> bool {
    unsafe { down(k) }
}
/// A paler tone for coloured text on dark glass.
pub fn light(c: Col) -> Col {
    let part = |s: u32| {
        let v = c >> s & 255;
        (v + (255 - v) * 2 / 5) << s
    };
    0xff000000 | part(16) | part(8) | part(0)
}

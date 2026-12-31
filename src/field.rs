//! A single-line text field with a caret, a selection and word movement.
use super::*;
#[derive(Default)]
pub struct Field {
    pub text: String,
    /// Byte offsets of the caret and of the other end of the selection.
    pub cur: usize,
    pub mark: usize,
    /// Left edge of every character in the last frame, for the mouse.
    stops: RefCell<Vec<(usize, i32)>>,
    shift: std::cell::Cell<i32>,
}
impl Field {
    pub fn new(text: String) -> Self {
        Self {
            cur: text.len(),
            mark: 0,
            text,
            ..Self::default()
        }
    }
    /// Select a file name without its extension.
    pub fn stem(text: String) -> Self {
        let end = text.rfind('.').filter(|&n| n > 0).unwrap_or(text.len());
        Self {
            cur: end,
            mark: 0,
            text,
            ..Self::default()
        }
    }
    fn range(&self) -> std::ops::Range<usize> {
        self.cur.min(self.mark)..self.cur.max(self.mark)
    }
    pub fn insert(&mut self, s: &str) {
        let r = self.range();
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        self.cur = r.start + s.len();
        self.text.replace_range(r, &s);
        self.mark = self.cur;
    }
    fn prev(&self, word: bool) -> usize {
        let head = &self.text[..self.cur];
        if word {
            let cut = head.trim_end_matches(|c: char| !c.is_alphanumeric());
            return cut
                .char_indices()
                .rev()
                .find(|(_, c)| !c.is_alphanumeric())
                .map_or(0, |(n, c)| n + c.len_utf8());
        }
        head.char_indices().next_back().map_or(0, |(n, _)| n)
    }
    fn next(&self, word: bool) -> usize {
        let tail = &self.text[self.cur..];
        if word {
            let skip = tail
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(tail.len());
            let gap = tail[skip..]
                .find(char::is_alphanumeric)
                .unwrap_or(tail.len() - skip);
            return self.cur + skip + gap;
        }
        self.cur + tail.chars().next().map_or(0, char::len_utf8)
    }
    /// Returns true when the text changed.
    pub unsafe fn key(&mut self, hwnd: HWND, k: u32, ctrl: bool, shift: bool) -> bool {
        match (ctrl, k) {
            (true, 65) => {
                self.mark = 0;
                self.cur = self.text.len()
            }
            (true, 67 | 88) => {
                let r = self.range();
                if r.is_empty() || !clip::put_text(hwnd, &self.text[r]) || k == 67 {
                    return false;
                }
                self.insert("");
                return true;
            }
            (true, 86) => {
                let s = clip::string(hwnd);
                self.insert(s.trim_matches(['\r', '\n']));
                return true;
            }
            (_, 8 | 46) => {
                if self.range().is_empty() {
                    self.mark = if k == 8 {
                        self.prev(ctrl)
                    } else {
                        self.next(ctrl)
                    }
                }
                self.insert("");
                return true;
            }
            (_, 35..=37 | 39) => {
                let r = self.range();
                self.cur = match k {
                    36 => 0,
                    35 => self.text.len(),
                    37 if !shift && !r.is_empty() => r.start,
                    39 if !shift && !r.is_empty() => r.end,
                    37 => self.prev(ctrl),
                    _ => self.next(ctrl),
                };
                if !shift {
                    self.mark = self.cur
                }
            }
            _ => (),
        }
        false
    }
    /// Move the caret to a horizontal window position.
    pub fn point(&mut self, x: i32, extend: bool) {
        let at = self
            .stops
            .borrow()
            .iter()
            .min_by_key(|(_, p)| (p - x).abs())
            .map_or(self.text.len(), |v| v.0);
        self.cur = at.min(self.text.len());
        if !extend {
            self.mark = self.cur
        }
    }
    pub fn word(&mut self) {
        self.mark = self.prev(true);
        self.cur = self.next(true);
        let r = self.range();
        self.cur = r.start + self.text[r].trim_end().len();
    }
    pub fn draw(&self, c: &mut Canvas, b: Box4, font: usize, accent: Col) {
        let [x, y, w, h] = b;
        let stops = c.text.borrow().stops(&self.text, font);
        let s = c.s;
        let unit = |v: i32| (v as f32 / s).round() as i32;
        let index = |n: usize| self.text[..n].chars().count();
        let caret = unit(stops[index(self.cur)]);
        let total = unit(*stops.last().unwrap());
        // Keep the caret visible with a little context.
        let mut shift = self.shift.get().min((total - w + 6).max(0));
        shift = shift.min((caret - 20).max(0)).max(caret - w + 8).max(0);
        self.shift.set(shift);
        *self.stops.borrow_mut() = self
            .text
            .char_indices()
            .map(|v| v.0)
            .chain([self.text.len()])
            .zip(stops.iter().map(|&v| x + unit(v) - shift))
            .collect();
        let old = c.limit(b);
        let r = self.range();
        if !r.is_empty() {
            let (a, z) = (unit(stops[index(r.start)]), unit(stops[index(r.end)]));
            c.rect(
                [x + a - shift, y + h / 2 - 11, z - a, 22],
                alpha(accent, 45),
                4,
            )
        }
        let room = total + 8;
        c.txt([x - shift, y, room.max(w), h], &self.text, font, WHITE, 0);
        c.rect([x + caret - shift, y + h / 2 - 9, 1, 18], WHITE, 0);
        c.restore(old)
    }
}

//! Software compositor. Everything is blended into one premultiplied BGRA buffer,
//! always inside `clip`, so a repaint only costs the pixels that changed.
use super::*;
use std::rc::Rc;

/// Straight (not premultiplied) 0xAARRGGBB.
pub type Col = u32;
pub const WHITE: Col = 0xfff5f6f8;
pub const DIM: Col = 0xa8eef1f8;
pub const FAINT: Col = 0x8ceef1f8;
pub const LINE: Col = 0x1cffffff;
pub const MID: Col = 0x17ffffff;
pub const SEL: Col = 0x2bffffff;
pub const DANGER: Col = 0xffff6b6b;

pub type Box4 = [i32; 4];
pub fn inside([x, y, w, h]: Box4, (a, b): (i32, i32)) -> bool {
    a >= x && a < x + w && b >= y && b < y + h
}
pub fn alpha(c: Col, percent: u32) -> Col {
    ((c >> 24) * percent / 100) << 24 | c & 0xffffff
}

/// Scale all four channels by `a` / 256.
#[inline(always)]
fn mul(c: u32, a: u32) -> u32 {
    let rb = (((c & 0xff00ff) * a) >> 8) & 0xff00ff;
    let ag = (((c >> 8) & 0xff00ff) * a) & 0xff00ff00;
    rb | ag
}
#[inline(always)]
fn over(dst: u32, src: u32) -> u32 {
    let a = src >> 24;
    src + mul(dst, 256 - (a + (a >> 7)))
}
/// Lay one premultiplied colour over a row of pixels.
fn cover_row(row: &mut [u32], c: u32) {
    #[cfg(target_arch = "x86_64")]
    let row = unsafe {
        // The same arithmetic as `over` for four pixels at a time. Every x64 CPU has SSE2.
        use std::arch::x86_64::*;
        let a = c >> 24;
        let keep = _mm_set1_epi16((256 - (a + (a >> 7))) as i16);
        let (add, zero) = (_mm_set1_epi32(c as i32), _mm_setzero_si128());
        let (blocks, rest) = row.as_chunks_mut::<4>();
        for block in blocks {
            let at = block.as_mut_ptr() as *mut __m128i;
            let v = _mm_loadu_si128(at);
            let half = |v| _mm_srli_epi16::<8>(_mm_mullo_epi16(v, keep));
            let low = half(_mm_unpacklo_epi8(v, zero));
            let high = half(_mm_unpackhi_epi8(v, zero));
            _mm_storeu_si128(at, _mm_add_epi8(_mm_packus_epi16(low, high), add))
        }
        rest
    };
    row.iter_mut().for_each(|p| *p = over(*p, c))
}
#[inline(always)]
fn mix(a: u32, b: u32, t: u32) -> u32 {
    mul(a, 256 - t) + mul(b, t)
}
fn premul(c: Col) -> u32 {
    let a = c >> 24;
    mul(c | 0xff000000, a + (a >> 7))
}
fn corner(dx: f32, dy: f32, r: f32) -> u32 {
    ((0.5 + r - (dx * dx + dy * dy).sqrt()).clamp(0., 1.) * 256.) as u32
}
/// Signed distance to a rounded box, negative inside.
fn sdf(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let (x, y) = (px.abs() - hw + r, py.abs() - hh + r);
    x.max(y).min(0.) + (x.max(0.).powi(2) + y.max(0.).powi(2)).sqrt() - r
}
/// Outward direction of the nearest edge.
fn normal(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> (f32, f32) {
    let (x, y) = (px.abs() - hw + r, py.abs() - hh + r);
    let (a, b) = if x > 0. && y > 0. {
        let l = (x * x + y * y).sqrt().max(0.001);
        (x / l, y / l)
    } else if x > y {
        (1., 0.)
    } else {
        (0., 1.)
    };
    (a * px.signum(), b * py.signum())
}

pub struct Bitmap {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

/// How a floating sheet of glass treats what lies below it.
#[derive(Clone, Copy)]
pub struct Glass {
    pub tint: Col,
    /// Blur radius in logical pixels.
    pub blur: f32,
    /// Light added on top, in percent. It fades towards the lower edge.
    pub film: u32,
    pub shadow: f32,
}
impl Glass {
    pub const BAR: Self = Self {
        tint: 0x5c14171f,
        blur: 4.5,
        film: 9,
        shadow: 10.,
    };
    pub const SHEET: Self = Self {
        tint: 0xb4171a22,
        blur: 11.,
        film: 6,
        shadow: 26.,
    };
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    stride: i32,
    rows: i32,
    pub w: i32,
    pub h: i32,
    pub s: f32,
    clip: [i32; 4],
    /// Vertical offset of scrolled content in physical pixels.
    pub dy: i32,
    /// Opacity of everything drawn, 0 to 256.
    pub alpha: u32,
    pub style: Style,
    pub blur: bool,
    pub hits: Vec<(Box4, Act)>,
    pub mouse: (i32, i32),
    pub text: Rc<RefCell<Text>>,
    lenses: Vec<[i32; 4]>,
}

fn dib(target: HDC, w: i32, h: i32) -> Option<(HDC, HBITMAP, HGDIOBJ, *mut u32)> {
    unsafe {
        let dc = CreateCompatibleDC(target);
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = 40;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return None;
        }
        Some((dc, bitmap, SelectObject(dc, bitmap), bits.cast()))
    }
}

impl Canvas {
    pub fn new(target: HDC, w: i32, h: i32, s: f32, text: Rc<RefCell<Text>>) -> Option<Self> {
        // Rounded up, so dragging a window edge rarely reallocates.
        let (stride, rows) = ((w + 127) & !127, (h + 127) & !127);
        let (dc, bitmap, old, bits) = dib(target, stride, rows)?;
        Some(Self {
            dc,
            bitmap,
            old,
            bits,
            stride,
            rows,
            w,
            h,
            s,
            clip: [0, 0, w, h],
            dy: 0,
            alpha: 256,
            style: Style::default(),
            blur: false,
            hits: vec![],
            mouse: (-1, -1),
            text,
            lenses: vec![],
        })
    }
    /// Reuse the buffer for a new window size where it is large enough and not wasteful.
    pub fn resize(&mut self, w: i32, h: i32, s: f32) -> bool {
        let area = self.stride as i64 * self.rows as i64;
        if s != self.s
            || w > self.stride
            || h > self.rows
            || area > 2 * (w as i64 + 256) * (h as i64 + 256)
        {
            return false;
        }
        (self.w, self.h) = (w, h);
        true
    }
    pub fn px(&self, n: i32) -> i32 {
        (n as f32 * self.s).round() as i32
    }
    pub fn area(&self, [x, y, w, h]: Box4) -> [i32; 4] {
        [
            self.px(x),
            self.px(y) + self.dy,
            self.px(x + w),
            self.px(y + h) + self.dy,
        ]
    }
    /// Nothing of this box is inside the part being repainted.
    pub fn skip(&self, b: Box4) -> bool {
        let [a, b, c, d] = self.area(b);
        a >= self.clip[2] || c <= self.clip[0] || b >= self.clip[3] || d <= self.clip[1]
    }
    /// Limit drawing to a box. Give the result back to `restore`.
    pub fn limit(&mut self, b: Box4) -> [i32; 4] {
        let old = self.clip;
        let n = self.area(b);
        self.clip = [
            old[0].max(n[0]),
            old[1].max(n[1]),
            old[2].min(n[2]),
            old[3].min(n[3]),
        ];
        old
    }
    pub fn restore(&mut self, clip: [i32; 4]) {
        self.clip = clip
    }
    #[inline(always)]
    fn row(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        debug_assert!(x0 >= 0 && x1 <= self.w && y >= 0 && y < self.h && x0 <= x1);
        unsafe {
            std::slice::from_raw_parts_mut(
                self.bits
                    .add(y as usize * self.stride as usize + x0 as usize),
                (x1 - x0) as usize,
            )
        }
    }
    /// Visit the visible pixels of a rounded box: solid spans, then the soft corner pixels.
    fn shape(
        &mut self,
        [x0, y0, x1, y1]: [i32; 4],
        r: f32,
        mut paint: impl FnMut(&mut [u32], i32, i32, u32),
    ) {
        let r = r.min((x1 - x0) as f32 / 2.).min((y1 - y0) as f32 / 2.);
        let reach = r.ceil() as i32;
        let [c0, d0, c1, d1] = self.clip;
        for y in y0.max(d0)..y1.min(d1) {
            let fy = y as f32 + 0.5;
            let dy = (y0 as f32 + r - fy).max(fy - y1 as f32 + r);
            let (mut a, mut b) = (x0, x1);
            if dy > 0. && reach > 0 {
                a += reach;
                b -= reach;
                for n in 0..reach {
                    let cover = corner(r - n as f32 - 0.5, dy, r);
                    if cover == 0 {
                        continue;
                    }
                    let (left, right) = (x0 + n, x1 - 1 - n);
                    if left >= c0 && left < c1 {
                        paint(self.row(y, left, left + 1), left, y, cover)
                    }
                    if right >= c0 && right < c1 && right != left {
                        paint(self.row(y, right, right + 1), right, y, cover)
                    }
                }
            }
            let (a, b) = (a.max(c0), b.min(c1));
            if a < b {
                paint(self.row(y, a, b), a, y, 256)
            }
        }
    }
    pub fn rect(&mut self, b: Box4, col: Col, r: i32) {
        self.fade2(b, col, col, r)
    }
    /// Vertical gradient between two colours of any opacity.
    pub fn fade2(&mut self, b: Box4, top: Col, bottom: Col, r: i32) {
        if self.skip(b) {
            return;
        }
        let area = self.area(b);
        let (p, q) = (
            mul(premul(top), self.alpha),
            mul(premul(bottom), self.alpha),
        );
        let len = (area[3] - area[1]).max(1);
        self.shape(area, r as f32 * self.s, |row, _, y, cover| {
            let c = if p == q {
                p
            } else {
                mix(p, q, ((y - area[1]) * 256 / len) as u32)
            };
            let c = if cover == 256 { c } else { mul(c, cover) };
            match c >> 24 {
                0 => (),
                255 => row.fill(c),
                _ => cover_row(row, c),
            }
        });
    }
    /// The bright line where light catches the edge of the glass.
    pub fn rim(&mut self, b: Box4, r: i32, strength: f32) {
        if self.skip(b) || strength <= 0. {
            return;
        }
        let [x0, y0, x1, y1] = self.area(b);
        let (hw, hh) = ((x1 - x0) as f32 / 2., (y1 - y0) as f32 / 2.);
        let (cx, cy) = (x0 as f32 + hw, y0 as f32 + hh);
        let r = (r as f32 * self.s).min(hw).min(hh);
        let s = self.s;
        let band = (1.4 * s).ceil() as i32;
        let reach = r.ceil() as i32 + band;
        let gain = strength * self.alpha as f32 / 256.;
        let [c0, d0, c1, d1] = self.clip;
        let light = |px: f32, py: f32| -> u32 {
            let d = -sdf(px, py, hw, hh, r);
            if d <= -0.5 || d > 1.4 * s {
                return 0;
            }
            let line = (1. - (d - 0.55 * s).abs() / (0.85 * s)).max(0.);
            let (nx, ny) = normal(px, py, hw, hh, r);
            let facing = nx * -0.49 + ny * -0.87;
            let lit = 0.20 + 0.80 * facing.max(0.).powf(1.7) + 0.42 * (-facing).max(0.).powf(2.4);
            ((gain * line * lit * (d + 0.5).min(1.)).min(1.) * 255.) as u32 * 0x01010101
        };
        for y in y0.max(d0)..y1.min(d1) {
            let py = y as f32 + 0.5 - cy;
            let curved = y < y0 + reach || y >= y1 - reach;
            let edge = y < y0 + band || y >= y1 - band;
            let width = if curved { reach } else { band };
            let ends = if 2 * width >= x1 - x0 {
                [(x0, x1), (0, 0)]
            } else {
                if edge {
                    // Between the corners the light is the same all along the edge.
                    let c = light(0., py);
                    let (a, b) = ((x0 + width).max(c0), (x1 - width).min(c1));
                    if c > 0 && a < b {
                        cover_row(self.row(y, a, b), c)
                    }
                }
                [(x0, x0 + width), (x1 - width, x1)]
            };
            for (a, b) in ends {
                for x in a.max(c0)..b.min(c1) {
                    let c = light(x as f32 + 0.5 - cx, py);
                    if c > 0 {
                        let p = &mut self.row(y, x, x + 1)[0];
                        *p = over(*p, c)
                    }
                }
            }
        }
    }
    pub fn shadow(&mut self, b: Box4, r: i32, size: f32, strength: f32) {
        let area = self.area(b);
        let soft = size * self.s;
        let drop = soft * 0.4;
        let [x0, y0, x1, y1] = area;
        let (hw, hh) = ((x1 - x0) as f32 / 2., (y1 - y0) as f32 / 2.);
        let (cx, cy) = (x0 as f32 + hw, y0 as f32 + hh);
        let r = (r as f32 * self.s).min(hw).min(hh);
        let grow = soft.ceil() as i32;
        let [c0, d0, c1, d1] = self.clip;
        let gain = strength * self.alpha as f32 / 256. * 255.;
        let hole = r.ceil() as i32 + 1;
        let dark = |px: f32, py: f32| -> u32 {
            let out = (sdf(px, py, hw, hh, r) + 0.5).clamp(0., 1.);
            if out == 0. {
                return 0;
            }
            let d = sdf(px, py - drop, hw - soft * 0.35, hh - soft * 0.35, r);
            let t = ((d + soft) / (2. * soft)).clamp(0., 1.);
            let fall = 1. - t * t * (3. - 2. * t);
            ((gain * fall * fall * out) as u32) << 24
        };
        let bend = hole + (soft * 0.5).ceil() as i32;
        for y in (y0 - grow).max(d0)..(y1 + grow + drop as i32).min(d1) {
            let py = y as f32 + 0.5 - cy;
            let parts = if y >= y0 + hole && y < y1 - hole {
                [(x0 - grow, x0), (x1, x1 + grow)]
            } else if 2 * bend >= x1 - x0 {
                [(x0 - grow, x1 + grow), (0, 0)]
            } else {
                let c = dark(0., py);
                let (a, b) = ((x0 + bend).max(c0), (x1 - bend).min(c1));
                if c > 0 && a < b {
                    cover_row(self.row(y, a, b), c)
                }
                [(x0 - grow, x0 + bend), (x1 - bend, x1 + grow)]
            };
            for (a, b) in parts {
                for x in a.max(c0)..b.min(c1) {
                    let c = dark(x as f32 + 0.5 - cx, py);
                    if c > 0 {
                        let p = &mut self.row(y, x, x + 1)[0];
                        *p = over(*p, c)
                    }
                }
            }
        }
    }
    /// A quiet sheet with nothing behind it but the window background.
    pub fn panel(&mut self, b: Box4, r: i32) {
        let shine = self.style.shine as u32;
        let liquid = self.style.mode == 0;
        let r = if liquid { r } else { r.min(12) };
        let film = 0x00ffffff;
        let (top, bottom) = if liquid {
            (12 + shine / 5, 7 + shine / 16)
        } else {
            (15, 15)
        };
        self.fade2(b, top << 24 | film, bottom << 24 | film, r);
        self.rim(b, r, if liquid { shine as f32 / 125. } else { 0.10 });
    }
    /// Convex glass floating over the picture below. It blurs, tints and bends it at the rim.
    pub fn lens(&mut self, b: Box4, r: i32, glass: Glass) {
        if b[2] <= 0 || b[3] <= 0 {
            return;
        }
        let area = self.area(b);
        self.lenses.push([
            area[0].max(0),
            area[1].max(0),
            area[2].min(self.w),
            area[3].min(self.h),
        ]);
        let liquid = self.style.mode == 0;
        let r = if liquid { r } else { r.min(12) };
        self.shadow(b, r, glass.shadow, 0.42);
        if self.skip(b) {
            return;
        }
        let shine = self.style.shine as u32;
        let [x0, y0, x1, y1] = area;
        let radius = glass.blur * self.s * if liquid { 1. } else { 1.6 };
        let k = if radius >= 7. {
            4
        } else if radius >= 3. {
            2
        } else {
            1
        };
        // A small copy of the backdrop, averaged, blurred and tinted once.
        let (w, h) = ((x1 - x0 + k - 1) / k, (y1 - y0 + k - 1) / k);
        let mut small = self.shrink(area, k, w, h);
        let step = (radius / k as f32).round().max(1.) as i32;
        for _ in 0..2 {
            blur(&mut small, w, h, step)
        }
        let tint = premul(glass.tint);
        let rows = h.max(2) as u32 - 1;
        for v in 0..h {
            let film = glass.film * (60 + shine) / 100;
            let light = film * (128 - 64 * v as u32 / rows) * 255 / 12800;
            let light = light * 0x01010101;
            for p in &mut small[(v * w) as usize..((v + 1) * w) as usize] {
                *p = over(over(if liquid { vivid(*p) } else { *p }, tint), light);
            }
        }
        // Interior rows interpolate the small picture; the rim looks further inside.
        let (hw, hh) = ((x1 - x0) as f32 / 2., (y1 - y0) as f32 / 2.);
        let rad = (r as f32 * self.s).min(hw).min(hh);
        let bend = if liquid {
            self.style.bend as f32 / 100.
        } else {
            0.
        };
        let bezel = if bend > 0. {
            (15. * self.s).min(hh).min(hw)
        } else {
            0.
        };
        let table: Vec<f32> = (0..=64)
            .map(|i| bend * 1.5 * bezel * (1. - i as f32 / 64.).powf(2.2))
            .collect();
        let sample = |x: f32, y: f32| -> u32 {
            let fx = ((x / k as f32 - 0.5).clamp(0., (w - 1) as f32) * 256.) as i32;
            let fy = ((y / k as f32 - 0.5).clamp(0., (h - 1) as f32) * 256.) as i32;
            let (u, v) = (fx >> 8, fy >> 8);
            let (u1, v1) = ((u + 1).min(w - 1), (v + 1).min(h - 1));
            let at = |u: i32, v: i32| small[(v * w + u) as usize];
            let t = (fx & 255) as u32;
            mix(
                mix(at(u, v), at(u1, v), t),
                mix(at(u, v1), at(u1, v1), t),
                (fy & 255) as u32,
            )
        };
        let glow = |d: f32| ((1. - d / bezel).powi(2) * shine as f32 * 0.22) as u32 * 0x01010101;
        let opacity = self.alpha;
        // Away from the left and right edge the bending only depends on the row, so one line
        // of the small picture is prepared and then stretched.
        let ends = bezel.max(rad).ceil() as i32 + k;
        let (flat0, flat1) = (x0 + ends, x1 - ends);
        let mut line = vec![0u32; w as usize];
        let mut ready = i32::MIN;
        self.shape(area, rad, |row, x, y, cover| {
            let cover = (cover * opacity) >> 8;
            let end = x + row.len() as i32;
            let (a, b) = (flat0.clamp(x, end), flat1.clamp(x, end));
            if a < b {
                if ready != y {
                    ready = y;
                    let ly = (y - y0) as f32 + 0.5;
                    let up = ly < hh;
                    let d = if up { ly } else { 2. * hh - ly };
                    if d >= bezel {
                        stretch_down(&small, w, h, ly / k as f32, !0, &mut line)
                    } else {
                        let push = table[(d * 64. / bezel) as usize] * if up { 1. } else { -1. };
                        for (by, mask) in [(1., 0xff00ff00), (1.12, 0xff0000), (0.88, 0xff)] {
                            let v = (ly + push * by) / k as f32;
                            stretch_down(&small, w, h, v, mask, &mut line)
                        }
                        let light = glow(d);
                        line.iter_mut().for_each(|p| *p = over(*p, light))
                    }
                }
                let part = &mut row[(a - x) as usize..(b - x) as usize];
                stretch_right(&line, a - x0, k, part, cover)
            }
            let start = x;
            // Beside the straight part of a side only the column matters.
            let ly = (y - y0) as f32 + 0.5;
            let upright = a < b && ly.min(2. * hh - ly) >= ends as f32;
            for (from, to) in [(x, a.min(b)), (a.max(b), end)] {
                for x in from..to {
                    let lx = (x - x0) as f32 + 0.5;
                    let (qx, qy) = (lx - hw, ly - hh);
                    let d = if upright {
                        lx.min(2. * hw - lx)
                    } else {
                        -sdf(qx, qy, hw, hh, rad)
                    };
                    let c = if upright {
                        let along = |x: f32| {
                            let f = ((x / k as f32 - 0.5).clamp(0., (w - 1) as f32) * 256.) as i32;
                            let (u, t) = ((f >> 8) as usize, (f & 255) as u32);
                            mix(line[u], line[(u + 1).min(w as usize - 1)], t)
                        };
                        if d >= bezel {
                            along(lx)
                        } else {
                            let push = table[(d * 64. / bezel) as usize] * qx.signum();
                            let c = along(lx - push) & 0xff00ff00
                                | along(lx - push * 1.12) & 0xff0000
                                | along(lx - push * 0.88) & 0xff;
                            over(c, glow(d))
                        }
                    } else if d >= bezel {
                        sample(lx, ly)
                    } else {
                        let (nx, ny) = normal(qx, qy, hw, hh, rad);
                        let push = table[(d.max(0.) * 64. / bezel) as usize];
                        let at = |k: f32| sample(lx - nx * push * k, ly - ny * push * k);
                        // Colours part slightly in the bent rim.
                        let c = at(1.) & 0xff00ff00 | at(1.12) & 0xff0000 | at(0.88) & 0xff;
                        over(c, glow(d.max(0.)))
                    };
                    let p = &mut row[(x - start) as usize];
                    *p = if cover == 256 { c } else { mix(*p, c, cover) }
                }
            }
        });
        self.rim(
            b,
            r,
            if liquid {
                0.12 + shine as f32 / 110.
            } else {
                0.16
            },
        );
    }
    /// The averages of blocks of `k` by `k` pixels.
    fn shrink(&self, [x0, y0, x1, y1]: [i32; 4], k: i32, w: i32, h: i32) -> Vec<u32> {
        let mut out = vec![0u32; (w * h) as usize];
        let shift = 2 * k.trailing_zeros();
        let source = |y: i32| unsafe {
            let y = y.min(y1 - 1).clamp(0, self.h - 1) as usize;
            std::slice::from_raw_parts(self.bits.add(y * self.stride as usize), self.w as usize)
        };
        let unpack = |v: u32| v >> shift & 0xff00ff;
        // Whole blocks inside the window. The rest looks at the nearest pixel that exists.
        let easy = if x0 >= 0 {
            (x1.min(self.w) - x0) / k
        } else {
            0
        };
        let mut sums = vec![(0u32, 0u32); w as usize];
        for v in 0..h {
            sums.fill((0, 0));
            for j in 0..k {
                let line = source(y0 + v * k + j);
                if easy > 0 {
                    let blocks = line[x0 as usize..].chunks_exact(k as usize);
                    for (sum, block) in sums[..easy as usize].iter_mut().zip(blocks) {
                        for p in block {
                            sum.0 += p & 0xff00ff;
                            sum.1 += p >> 8 & 0xff00ff
                        }
                    }
                }
                for u in easy..w {
                    for i in 0..k {
                        let x = (x0 + u * k + i).min(x1 - 1).clamp(0, self.w - 1);
                        let p = line[x as usize];
                        sums[u as usize].0 += p & 0xff00ff;
                        sums[u as usize].1 += p >> 8 & 0xff00ff
                    }
                }
            }
            for (out, sum) in out[(v * w) as usize..].iter_mut().zip(&sums) {
                *out = unpack(sum.0) | unpack(sum.1) << 8
            }
        }
        out
    }
    /// Parts of the last frame that depend on the pixels below them.
    pub fn grow(&self, mut r: [i32; 4]) -> [i32; 4] {
        loop {
            let before = r;
            for l in &self.lenses {
                if l[0] < r[2] && l[2] > r[0] && l[1] < r[3] && l[3] > r[1] {
                    r = [
                        r[0].min(l[0]),
                        r[1].min(l[1]),
                        r[2].max(l[2]),
                        r[3].max(l[3]),
                    ]
                }
            }
            if r == before {
                return r;
            }
        }
    }
    fn background(&self, y: i32) -> u32 {
        let shade = self.style.shade as u32;
        let t = (y * 256 / self.h.max(1)) as u32;
        if self.blur {
            let a = shade * 245 / 100 + 10;
            let glint = if self.style.mode == 0 {
                (256 - t) * self.style.shine as u32 / 2600
            } else {
                0
            };
            over(premul(a << 24 | 0x05070c), glint * 0x01010101)
        } else {
            let dim = 256 - shade * 2;
            mul(mix(0xff272b35, 0xff14161b, t), dim) | 0xff000000
        }
    }
    /// Start repainting one part of the window.
    pub fn begin(&mut self, part: Option<[i32; 4]>, mouse: (i32, i32)) {
        let full = [0, 0, self.w, self.h];
        let c = part.unwrap_or(full);
        self.clip = [c[0].max(0), c[1].max(0), c[2].min(self.w), c[3].min(self.h)];
        self.dy = 0;
        self.alpha = 256;
        self.mouse = mouse;
        self.hits.clear();
        self.lenses.clear();
        let [x0, y0, x1, y1] = self.clip;
        for y in y0..y1 {
            let c = self.background(y);
            self.row(y, x0, x1.max(x0)).fill(c)
        }
    }
    pub fn wipe(&mut self, b: Box4) {
        let [x0, y0, x1, y1] = self.area(b);
        let (a, z) = (x0.max(self.clip[0]), x1.min(self.clip[2]));
        if a < z {
            for y in y0.max(self.clip[1])..y1.min(self.clip[3]) {
                let c = self.background(y);
                self.row(y, a, z).fill(c)
            }
        }
    }
    /// Dissolve what is already drawn into the background, completely at the top.
    pub fn dissolve(&mut self, b: Box4) {
        let [x0, y0, x1, y1] = self.area(b);
        let len = (y1 - y0).max(1);
        let (a, z) = (x0.max(self.clip[0]), x1.min(self.clip[2]));
        if a >= z {
            return;
        }
        for y in y0.max(self.clip[1])..y1.min(self.clip[3]) {
            let t = (y - y0) as f32 / len as f32;
            let keep = (t * t * (3. - 2. * t) * 256.) as u32;
            let bg = self.background(y);
            for p in self.row(y, a, z) {
                *p = mix(bg, *p, keep)
            }
        }
    }
    fn mask(&mut self, m: &Mask, x: i32, y: i32, col: Col) {
        let c = mul(premul(col), self.alpha);
        let [x0, y0, x1, y1] = self.clip;
        let (a, b) = (x.max(x0), (x + m.w).min(x1));
        if a >= b {
            return;
        }
        for row in y.max(y0)..(y + m.h).min(y1) {
            let src = &m.px[((row - y) * m.w + a - x) as usize..][..(b - a) as usize];
            for (d, &v) in self.row(row, a, b).iter_mut().zip(src) {
                if v != 0 {
                    let v = v as u32;
                    *d = over(*d, mul(c, v + (v >> 7)))
                }
            }
        }
    }
    /// One line of text, cut with an ellipsis. `align` is 0 left, 1 centre, 2 right.
    pub fn txt(&mut self, b: Box4, t: &str, font: usize, col: Col, align: u32) {
        if b[2] <= 0 || t.is_empty() || self.skip(b) {
            return;
        }
        let [x0, y0, x1, y1] = self.area(b);
        let m = self.text.borrow_mut().line(t, font, x1 - x0);
        let x = match align {
            0 => x0,
            1 => x0 + (x1 - x0 - m.w) / 2,
            _ => x1 - m.w,
        };
        self.mask(&m, x, y0 + (y1 - y0 - m.h) / 2, col)
    }
    /// Up to two centred lines, for names below an icon.
    pub fn wrap(&mut self, b: Box4, t: &str, font: usize, col: Col) {
        if self.skip(b) {
            return;
        }
        let [x0, y0, x1, y1] = self.area(b);
        let m = self.text.borrow_mut().block(t, font, x1 - x0, y1 - y0);
        self.mask(&m, x0, y0, col)
    }
    /// Width of a text in logical pixels.
    pub fn measure(&self, t: &str, font: usize) -> i32 {
        (self.text.borrow_mut().line(t, font, i32::MAX).w as f32 / self.s).ceil() as i32
    }
    pub fn sym(&mut self, b: Box4, sym: Sym, size: i32, col: Col) {
        if self.skip(b) {
            return;
        }
        let [x0, y0, x1, y1] = self.area(b);
        let m = self.text.borrow_mut().symbol(sym, self.px(size));
        self.mask(&m, (x0 + x1 - m.w) / 2, (y0 + y1 - m.h) / 2, col)
    }
    /// A built-in file icon, drawn for the exact pixel size.
    pub fn art(&mut self, kind: usize, x: i32, y: i32, size: i32, col: u32) {
        let b = [x, y, size, size];
        if self.skip(b) {
            return;
        }
        let m = self.text.borrow_mut().art(kind, self.px(size));
        let [x, y, ..] = self.area(b);
        self.image(&m, [x, y, x + m.w, y + m.h], 0., col)
    }
    /// Fit a picture into a box, keeping its proportions. Returns the logical box it covers.
    pub fn picture(&mut self, m: &Bitmap, b: Box4, r: i32) -> Box4 {
        let [x0, y0, x1, y1] = self.area(b);
        let (bw, bh) = (x1 - x0, y1 - y0);
        let (mut w, mut h) = (m.w, m.h);
        if w > bw || h > bh {
            let k = (bw as f32 / w as f32).min(bh as f32 / h as f32);
            w = ((w as f32 * k) as i32).max(1);
            h = ((h as f32 * k) as i32).max(1);
        }
        let (x, y) = (x0 + (bw - w) / 2, y0 + (bh - h) / 2);
        if !self.skip(b) {
            self.image(m, [x, y, x + w, y + h], r as f32 * self.s, 256);
        }
        let u = |v: i32| (v as f32 / self.s).round() as i32;
        [u(x), u(y - self.dy), u(w), u(h)]
    }
    fn image(&mut self, m: &Bitmap, area: [i32; 4], r: f32, opacity: u32) {
        let (w, h) = (area[2] - area[0], area[3] - area[1]);
        if w <= 0 || h <= 0 || m.w <= 0 || m.h <= 0 {
            return;
        }
        let exact = (w, h) == (m.w, m.h);
        let opacity = (opacity * self.alpha) >> 8;
        let (kx, ky) = (m.w as f32 / w as f32, m.h as f32 / h as f32);
        self.shape(area, r, |row, x, y, cover| {
            let cover = (cover * opacity) >> 8;
            let (u, v) = (x - area[0], y - area[1]);
            if exact {
                let src = &m.px[(v * m.w + u) as usize..];
                for (d, &c) in row.iter_mut().zip(src) {
                    if c >> 24 != 0 {
                        *d = over(*d, mul(c, cover))
                    }
                }
                return;
            }
            let fy = (((v as f32 + 0.5) * ky - 0.5).max(0.) * 256.) as i32;
            let (v0, v1) = ((fy >> 8).min(m.h - 1), ((fy >> 8) + 1).min(m.h - 1));
            for (i, d) in row.iter_mut().enumerate() {
                let fx = (((u + i as i32) as f32 + 0.5) * kx - 0.5).max(0.) * 256.;
                let fx = fx as i32;
                let (u0, u1) = ((fx >> 8).min(m.w - 1), ((fx >> 8) + 1).min(m.w - 1));
                let at = |u: i32, v: i32| m.px[(v * m.w + u) as usize];
                let t = (fx & 255) as u32;
                let c = mix(
                    mix(at(u0, v0), at(u1, v0), t),
                    mix(at(u0, v1), at(u1, v1), t),
                    (fy & 255) as u32,
                );
                *d = over(*d, mul(c, cover))
            }
        });
    }
    pub fn button(&mut self, b: Box4, sym: Sym, name: &str, a: Act, on: bool) {
        let [x, y, w, h] = b;
        let hot = inside(b, self.mouse);
        if hot || on {
            self.rect(b, if on { SEL } else { MID }, 11.min(h / 2))
        }
        self.hits.push((b, a));
        if name.is_empty() {
            self.sym(b, sym, 18, if hot || on { WHITE } else { 0xd8f0f2f8 })
        } else {
            self.sym([x + 4, y, 32, h], sym, 18, if on { WHITE } else { DIM });
            self.txt([x + 40, y, w - 48, h], name, BODY, WHITE, 0)
        }
    }
    /// The wide confirming button of a dialog.
    pub fn pill(&mut self, b: Box4, name: &str, a: Act, col: Col) {
        self.rect(b, col, b[3] / 2);
        self.rim(b, b[3] / 2, 0.55);
        if inside(b, self.mouse) {
            self.rect(b, MID, b[3] / 2)
        }
        self.txt(b, name, BOLD, WHITE, 1);
        self.hits.push((b, a));
    }
    pub unsafe fn layer(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 250,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x, y },
            &SIZE {
                cx: self.w,
                cy: self.h,
            },
            self.dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
    /// Start with nothing at all, for the floating drag preview.
    pub fn clear(&mut self) {
        self.begin(None, (-1, -1));
        for y in 0..self.h {
            self.row(y, 0, self.w).fill(0)
        }
    }
    /// The finished picture as tightly packed BGRA.
    #[cfg(test)]
    pub fn pixels(&mut self) -> Vec<u8> {
        let mut out = vec![];
        for y in 0..self.h {
            for p in self.row(y, 0, self.w) {
                out.extend(p.to_le_bytes())
            }
        }
        out
    }
    pub unsafe fn show(&self, target: HDC, r: Option<[i32; 4]>) {
        let [x, y, a, b] = r.unwrap_or([0, 0, self.w, self.h]);
        BitBlt(target, x, y, a - x, b - y, self.dc, x, y, SRCCOPY);
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
/// A little more colour, so a tinted blur does not turn grey.
fn vivid(p: u32) -> u32 {
    let (r, g, b) = (
        (p >> 16 & 255) as i32,
        (p >> 8 & 255) as i32,
        (p & 255) as i32,
    );
    let a = (p >> 24) as i32;
    let grey = (r * 67 + g * 174 + b * 15) >> 8;
    let boost = |v: i32| (grey + (v - grey) * 360 / 256).clamp(0, a) as u32;
    p & 0xff000000 | boost(r) << 16 | boost(g) << 8 | boost(b)
}
/// One line between two lines of a small picture. Only the channels in `mask` are written.
fn stretch_down(small: &[u32], w: i32, h: i32, y: f32, mask: u32, line: &mut [u32]) {
    let f = ((y - 0.5).clamp(0., (h - 1) as f32) * 256.) as i32;
    let row = |v: i32| &small[(v.min(h - 1) * w) as usize..][..w as usize];
    let (a, b, t) = (row(f >> 8), row((f >> 8) + 1), (f & 255) as u32);
    for ((out, a), b) in line.iter_mut().zip(a).zip(b) {
        *out = *out & !mask | mix(*a, *b, t) & mask
    }
}
/// Widen a line `k` times, starting `from` pixels into the result.
fn stretch_right(line: &[u32], from: i32, k: i32, out: &mut [u32], cover: u32) {
    let last = line.len() - 1;
    let shift = k.trailing_zeros();
    for (i, p) in out.iter_mut().enumerate() {
        let f = (((2 * (from + i as i32) + 1) * 128) >> shift) - 128;
        let u = (f >> 8) as usize;
        let c = blend(line[u.min(last)], line[(u + 1).min(last)], (f & 255) as u32);
        *p = if cover == 256 { c } else { blend(*p, c, cover) }
    }
}
/// `mix` with all channels in one register.
#[inline(always)]
fn blend(a: u32, b: u32, t: u32) -> u32 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::*;
        let wide = |v: u32| _mm_unpacklo_epi8(_mm_cvtsi32_si128(v as i32), _mm_setzero_si128());
        let part =
            |v, k: u32| _mm_srli_epi16::<8>(_mm_mullo_epi16(wide(v), _mm_set1_epi16(k as i16)));
        let sum = _mm_add_epi16(part(a, 256 - t), part(b, t));
        _mm_cvtsi128_si32(_mm_packus_epi16(sum, sum)) as u32
    }
    #[cfg(not(target_arch = "x86_64"))]
    mix(a, b, t)
}
/// Box blur of radius `r` in both directions. Cost does not depend on the radius.
fn blur(px: &mut [u32], w: i32, h: i32, r: i32) {
    let mut line = vec![0u32; w.max(h) as usize];
    let mut run = |start: usize, step: usize, len: i32| {
        let r = r.min(len - 1);
        if r <= 0 {
            return;
        }
        for (i, v) in line[..len as usize].iter_mut().enumerate() {
            *v = px[start + i * step]
        }
        let split = |v: u32| ((v & 0xff00ff) as u64 | ((v >> 8 & 0xff00ff) as u64) << 32,).0;
        // Four sums of up to 16 bits each travel in one register.
        let n = 2 * r as u64 + 1;
        let scale = 65536 / n as u32;
        let mut sum = split(line[0]) * (r as u64 + 1);
        for i in 1..=r {
            sum += split(line[i as usize])
        }
        for i in 0..len {
            let ch = |s: u32| (((sum >> s & 0xffff) as u32 * scale + 32768) >> 16).min(255);
            px[start + i as usize * step] = ch(0) | ch(32) << 8 | ch(16) << 16 | ch(48) << 24;
            sum += split(line[(i + r + 1).min(len - 1) as usize]);
            sum -= split(line[(i - r).max(0) as usize]);
        }
    };
    for y in 0..h {
        run((y * w) as usize, 1, w)
    }
    for x in 0..w {
        run(x as usize, w as usize, h)
    }
}

pub const BODY: usize = 0;
pub const SMALL: usize = 1;
pub const BOLD: usize = 2;
pub const TITLE: usize = 3;
pub const MONO: usize = 4;
const FONTS: [(i32, i32, [&str; 2]); 5] = [
    (14, 400, ["Segoe UI Variable Text", "Segoe UI"]),
    (12, 400, ["Segoe UI Variable Small", "Segoe UI"]),
    (14, 600, ["Segoe UI Variable Text", "Segoe UI"]),
    (20, 600, ["Segoe UI Variable Display", "Segoe UI"]),
    (12, 400, ["Cascadia Mono", "Consolas"]),
];
pub struct Mask {
    w: i32,
    h: i32,
    px: Vec<u8>,
}
/// Rasterised text and icons. GDI draws each string once; frames only blend the result.
pub struct Text {
    s: f32,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
    fonts: [HFONT; 5],
    masks: std::collections::HashMap<u64, Rc<Mask>>,
    arts: std::collections::HashMap<(usize, i32), Rc<Bitmap>>,
    bytes: usize,
}
const TEXT_LIMIT: usize = 3 << 20;
fn key(parts: [i32; 3], t: &str) -> u64 {
    let mut n = 0xcbf29ce484222325u64;
    let bytes = parts.iter().flat_map(|v| v.to_le_bytes());
    for b in bytes.chain(t.bytes()) {
        n = (n ^ b as u64).wrapping_mul(0x100000001b3)
    }
    n
}
impl Text {
    pub fn new(s: f32) -> Option<Rc<RefCell<Self>>> {
        let (w, h) = (1024, 64);
        let (dc, bitmap, old, bits) = dib(null_mut(), w, h)?;
        unsafe {
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, 0xffffff);
            let fonts = FONTS.map(|(size, weight, names)| {
                let make = |name: &str| {
                    CreateFontW(
                        -((size as f32 * s).round() as i32),
                        0,
                        0,
                        0,
                        weight,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        4,
                        0,
                        wide(name).as_ptr(),
                    )
                };
                // GDI replaces a missing family silently, so ask what it picked.
                let font = make(names[0]);
                let before = SelectObject(dc, font);
                let mut face = [0u16; 64];
                let len = GetTextFaceW(dc, 64, face.as_mut_ptr()).max(1) as usize - 1;
                SelectObject(dc, before);
                if String::from_utf16_lossy(&face[..len.min(63)]) == names[0] {
                    return font;
                }
                DeleteObject(font);
                make(names[1])
            });
            Some(Rc::new(RefCell::new(Self {
                s,
                dc,
                bitmap,
                old,
                bits,
                w,
                h,
                fonts,
                masks: Default::default(),
                arts: Default::default(),
                bytes: 0,
            })))
        }
    }
    pub fn scale(&self) -> f32 {
        self.s
    }
    fn keep(&mut self, id: u64, m: Mask) -> Rc<Mask> {
        if self.bytes > TEXT_LIMIT {
            self.masks.clear();
            self.bytes = 0
        }
        self.bytes += m.px.len() + 96;
        let m = Rc::new(m);
        self.masks.insert(id, m.clone());
        m
    }
    fn draw(&mut self, t: &str, font: usize, w: i32, h: i32, flags: u32) -> Mask {
        if w > self.w || h > self.h {
            let (nw, nh) = (w.max(self.w), h.max(self.h));
            if let Some((dc, bitmap, old, bits)) = dib(null_mut(), nw, nh) {
                unsafe {
                    SelectObject(self.dc, self.old);
                    DeleteObject(self.bitmap);
                    DeleteDC(self.dc);
                    SetBkMode(dc, TRANSPARENT as _);
                    SetTextColor(dc, 0xffffff);
                }
                (self.dc, self.bitmap, self.old, self.bits) = (dc, bitmap, old, bits);
                (self.w, self.h) = (nw, nh)
            }
        }
        let (w, h) = (w.min(self.w), h.min(self.h));
        unsafe {
            PatBlt(self.dc, 0, 0, w, h, BLACKNESS);
            let old = SelectObject(self.dc, self.fonts[font]);
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            DrawTextW(self.dc, wide(t).as_ptr(), -1, &mut rc, flags | DT_NOPREFIX);
            SelectObject(self.dc, old);
            GdiFlush();
            let mut px = Vec::with_capacity((w * h) as usize);
            for y in 0..h {
                let row = std::slice::from_raw_parts(
                    self.bits.add(y as usize * self.w as usize),
                    w as usize,
                );
                px.extend(row.iter().map(|p| (p >> 8) as u8));
            }
            Mask { w, h, px }
        }
    }
    /// Distance from the start to the end of every character, in physical pixels.
    pub fn stops(&self, t: &str, font: usize) -> Vec<i32> {
        let mut out = vec![0];
        unsafe {
            let old = SelectObject(self.dc, self.fonts[font]);
            let units: Vec<u16> = t.encode_utf16().collect();
            let mut each = vec![0i32; units.len() + 1];
            let mut size = zeroed();
            GetTextExtentExPointW(
                self.dc,
                units.as_ptr(),
                units.len() as i32,
                0,
                null_mut(),
                each.as_mut_ptr(),
                &mut size,
            );
            SelectObject(self.dc, old);
            let mut n = 0;
            for c in t.chars() {
                n += c.len_utf16();
                out.push(each[n - 1])
            }
        }
        out
    }
    fn size(&self, t: &str, font: usize) -> SIZE {
        unsafe {
            let old = SelectObject(self.dc, self.fonts[font]);
            let units: Vec<u16> = t.encode_utf16().collect();
            let mut size = zeroed();
            GetTextExtentPoint32W(self.dc, units.as_ptr(), units.len() as i32, &mut size);
            SelectObject(self.dc, old);
            size
        }
    }
    fn line(&mut self, t: &str, font: usize, room: i32) -> Rc<Mask> {
        let id = key([font as i32, i32::MAX, 0], t);
        if let Some(m) = self.masks.get(&id) {
            if m.w <= room {
                return m.clone();
            }
        }
        // A very long name is only ever drawn shortened.
        let t = match t.char_indices().nth(1000) {
            Some((n, _)) => &t[..n],
            None => t,
        };
        let size = self.size(t, font);
        let whole = size.cx + 2;
        let (id, w) = if whole <= room {
            (id, whole)
        } else {
            (key([font as i32, room, 0], t), room)
        };
        if let Some(m) = self.masks.get(&id) {
            return m.clone();
        }
        let flags = DT_SINGLELINE | if w < whole { DT_END_ELLIPSIS } else { 0 };
        let m = self.draw(t, font, w.max(1), size.cy.max(1), flags);
        self.keep(id, m)
    }
    fn block(&mut self, t: &str, font: usize, w: i32, h: i32) -> Rc<Mask> {
        let id = key([font as i32, w, h], t);
        if let Some(m) = self.masks.get(&id) {
            return m.clone();
        }
        let m = self.draw(
            t,
            font,
            w,
            h,
            DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_CENTER,
        );
        self.keep(id, m)
    }
    fn symbol(&mut self, sym: Sym, size: i32) -> Rc<Mask> {
        let id = key([-1, sym as i32, size], "");
        if let Some(m) = self.masks.get(&id) {
            return m.clone();
        }
        let m = Mask {
            w: size,
            h: size,
            px: symbols::draw(sym, size),
        };
        self.keep(id, m)
    }
    fn art(&mut self, kind: usize, size: i32) -> Rc<Bitmap> {
        if self.arts.len() > 80 {
            self.arts.clear()
        }
        self.arts
            .entry((kind, size))
            .or_insert_with(|| {
                Rc::new(Bitmap {
                    w: size,
                    h: size,
                    px: art::draw(kind, size),
                })
            })
            .clone()
    }
}
impl Drop for Text {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
            for f in self.fonts {
                DeleteObject(f);
            }
        }
    }
}

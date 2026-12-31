//! Window, messages and frame scheduling.
#![windows_subsystem = "windows"]
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    mem::{size_of, zeroed},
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
        Controls::{MARGINS, WM_MOUSELEAVE},
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::*,
        WindowsAndMessaging::*,
    },
};
mod app;
mod art;
mod clip;
mod drag;
mod field;
mod glass;
mod menu;
mod model;
mod open_with;
mod ops;
mod paint;
mod peek;
mod preview;
mod shell;
mod symbols;
mod tabs;
mod thumbs;
mod view;
use app::*;
use field::Field;
use glass::*;
use menu::*;
use model::*;
use paint::*;
use symbols::Sym;
use tabs::*;
use thumbs::Thumbs;
use view::*;
use Act::*;

static EN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn tr(pl: &'static str, en: &'static str) -> &'static str {
    if EN.load(Ordering::Relaxed) {
        en
    } else {
        pl
    }
}
fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
/// Unlike the standard library, this never replaces an existing file.
fn rename(p: &Path, to: &Path) -> std::io::Result<()> {
    if unsafe { MoveFileW(wide(p).as_ptr(), wide(to).as_ptr()) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
unsafe fn down(k: i32) -> bool {
    GetKeyState(k) < 0
}

thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}

impl App {
    fn invalidate(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    /// True while something glides and the next frame should follow at once.
    fn moving(&self) -> bool {
        [
            &self.scroll,
            &self.enter,
            &self.pop,
            &self.tab_x,
            &self.bar_w,
        ]
        .iter()
        .any(|g| g.v != g.to)
            || self.band.is_some() && self.pull() != 0.
    }
    /// Speed of scrolling while a selection box leaves the list.
    fn pull(&self) -> f32 {
        let (top, end) = (self.top(), self.size.1 - 20);
        let y = self.mouse.1;
        let (w, h) = self.size;
        let v = (y - top).min(0) + (y - end).max(0);
        let at = self.scroll.v;
        if v < 0 && at <= 0. || v > 0 && at >= self.limit(w, h) {
            return 0.;
        }
        v as f32 * 12.
    }
    /// Advance everything that glides and mark what it touches.
    fn tick(&mut self, dt: f32) {
        let (w, h) = self.size;
        let content = self.content(w, h);
        let pull = self.pull();
        if self.band.is_some() && pull != 0. {
            let to = (self.scroll.v + pull * dt).clamp(0., self.limit(w, h));
            self.scroll.snap(to);
            self.mark();
            self.dirty = true
        }
        if self.scroll.step(dt, 20., 0.4) | self.enter.step(dt, 16., 0.01) {
            self.touch(content)
        }
        if self.pop.step(dt, 24., 0.01) {
            self.dirty = true
        }
        if self.tab_x.step(dt, 18., 0.5) {
            self.touch([0, 0, w, 48])
        }
        if self.bar_w.step(dt, 20., 0.6) {
            self.touch([content[0], h - 70, content[2], 70])
        }
    }
    /// Scroll while files are held near the upper or lower end of the list.
    pub fn creep(&mut self, y: i32) {
        let mut p = POINT { x: 0, y };
        unsafe {
            ScreenToClient(self.hwnd, &mut p);
        }
        let y = (p.y as f32 / self.scale) as i32;
        let (w, h) = self.size;
        let by = if (self.top() - 30..self.top() + 24).contains(&y) {
            -9.
        } else if y > h - 44 {
            9.
        } else {
            return;
        };
        let to = (self.scroll.v + by).clamp(0., self.limit(w, h));
        if to != self.scroll.v {
            self.scroll.snap(to);
            self.dirty = true;
            self.invalidate()
        }
    }
    /// Update the hover highlight. Returns false when nothing visible changed.
    fn hover(&mut self, to: (i32, i32)) -> bool {
        let top = |hits: &[(Box4, Act)], p| {
            hits.iter()
                .rposition(|(b, _)| inside(*b, p))
                .map(|n| hits[n])
        };
        let (a, b) = (top(&self.hits, self.mouse), top(&self.hits, to));
        self.mouse = to;
        if a == b {
            return false;
        }
        for (b, act) in [a, b].into_iter().flatten() {
            // A tile reaches further below the bars than its clickable part.
            let [x, y, w, h] = match act {
                Act::Row(n) => self.spot(n).unwrap_or(b),
                _ => b,
            };
            // Only controls light up. The large areas behind them do not.
            if w < self.size.0 {
                self.touch([x - 2, y - 2, w + 4, h + 4])
            }
        }
        !self.damage.is_empty()
    }
    unsafe fn paint(&mut self, dc: HDC, printing: bool, w: i32, h: i32) {
        let s = self.scale;
        let text = match self.text.take().filter(|t| t.borrow().scale() == s) {
            Some(t) => t,
            None => match Text::new(s) {
                Some(t) => t,
                None => return,
            },
        };
        self.text = Some(text.clone());
        let mut c = match self.canvas.take() {
            Some(mut c) => {
                let same = (c.w, c.h) == (w, h);
                if c.resize(w, h, s) {
                    self.dirty |= !same;
                    Some(c)
                } else {
                    None
                }
            }
            None => None,
        };
        if c.is_none() {
            c = Canvas::new(dc, w, h, s, text);
            self.dirty = true
        }
        let Some(mut c) = c else {
            return;
        };
        // The background is painted before `render` starts.
        (c.style, c.blur) = (self.style, self.blur);
        let (lw, lh) = ((w as f32 / s) as i32, (h as f32 / s) as i32);
        let damage = std::mem::take(&mut self.damage);
        if std::mem::take(&mut self.dirty) {
            c.begin(None, self.mouse);
            self.render(&mut c, lw, lh);
            c.show(dc, None)
        } else {
            for part in merge(&c, damage) {
                c.begin(Some(part), self.mouse);
                self.render(&mut c, lw, lh);
                if !printing {
                    c.show(dc, Some(part))
                }
            }
            if printing {
                c.show(dc, None)
            }
        }
        if !c.hits.is_empty() {
            std::mem::swap(&mut self.hits, &mut c.hits)
        }
        self.canvas = Some(c);
        // DWM keeps the presented image, so an idle window needs no buffer.
        SetTimer(self.hwnd, 3, 4000, None);
    }
}
/// Turn damaged boxes into few pixel areas that do not cut through glass or overlap.
fn merge(c: &Canvas, damage: Vec<Box4>) -> Vec<[i32; 4]> {
    let mut parts: Vec<[i32; 4]> = vec![];
    for [x, y, w, h] in damage {
        let k = |v: i32| v as f32 * c.s;
        let r = c.grow([
            (k(x).floor() as i32 - 1).max(0),
            (k(y).floor() as i32 - 1).max(0),
            (k(x + w).ceil() as i32 + 1).min(c.w),
            (k(y + h).ceil() as i32 + 1).min(c.h),
        ]);
        if r[0] >= r[2] || r[1] >= r[3] {
            continue;
        }
        parts.push(r);
    }
    loop {
        let mut joined = false;
        'search: for i in 0..parts.len() {
            for j in i + 1..parts.len() {
                let (a, b) = (parts[i], parts[j]);
                if a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] {
                    parts[i] = c.grow([
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]);
                    parts.swap_remove(j);
                    joined = true;
                    break 'search;
                }
            }
        }
        if !joined {
            return parts;
        }
    }
}

/// Buttons of the title bar that Windows wants to know about, for its Snap layouts.
unsafe fn frame_hit(a: &App, (x, y): (i32, i32), width: i32, height: i32) -> u32 {
    if IsZoomed(a.hwnd) == 0 {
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
            return hit;
        }
    }
    match a.under((x, y)) {
        Max => HTMAXBUTTON,
        Empty if y < 50 && a.dialog.is_none() && a.menu.is_none() => HTCAPTION,
        _ => HTCLIENT,
    }
}
unsafe extern "system" fn procwin(hwnd: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_NCCALCSIZE => return 0,
        // -1 keeps Windows from drawing a light frame over the window when the focus changes.
        // Always 1, because the glass turns into a grey slab in windows that count as inactive.
        WM_NCACTIVATE => {
            DefWindowProcW(hwnd, m, 1, -1);
            return 1;
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(l as *mut MINMAXINFO);
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) != 0 {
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
            mm.ptMinTrackSize = POINT {
                x: 820 * s / 96,
                y: 520 * s / 96,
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
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            if let Some(r) = shell::menu_message(m, w, l) {
                return r;
            }
        }
        _ => (),
    }
    let mut after = None;
    let result = APP.with(|cell| {
        let mut borrow = cell.try_borrow_mut().ok()?;
        let a = borrow.as_mut()?;
        let result = handle(a, hwnd, m, w, l);
        after = a.after.take();
        result
    });
    if let Some(job) = after {
        finish(hwnd, job)
    }
    result.unwrap_or_else(|| DefWindowProcW(hwnd, m, w, l))
}
/// Drags, menus and dialogs of Windows run their own message loop and paint through us.
unsafe fn finish(hwnd: HWND, job: After) {
    let mut note = None;
    let mut picked = None;
    match job {
        After::Drag(paths) => {
            if drag::start(hwnd, &paths).is_err() {
                note = Some(tr(
                    "Nie udało się przeciągnąć plików",
                    "Could not drag files",
                ))
            }
        }
        After::Native(paths, dir) => {
            if shell::native_menu(hwnd, &paths, &dir).is_err() {
                note = Some(tr("Menu systemu niedostępne", "Windows menu unavailable"))
            }
        }
        After::Browse(path) => picked = open_with::browse(hwnd).map(|exe| (path, exe)),
    }
    APP.with(|cell| {
        if let Some(a) = cell.borrow_mut().as_mut() {
            a.dragging = false;
            a.drop_on = None;
            a.dirty = true;
            if let Some(s) = note {
                a.note = s.into()
            }
            if let Some((path, exe)) = picked {
                a.launch(&path, exe)
            }
            a.invalidate()
        }
    })
}
/// One message for a window that has its state. None passes it on to Windows.
unsafe fn handle(a: &mut App, hwnd: HWND, m: u32, w: usize, l: isize) -> Option<isize> {
    let s = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
    a.scale = s;
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    let (width, height) = ((r.right as f32 / s) as i32, (r.bottom as f32 / s) as i32);
    let mut p = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    if matches!(m, WM_NCHITTEST | WM_NCMOUSEMOVE | WM_NCLBUTTONUP) {
        ScreenToClient(hwnd, &mut p);
    }
    let (x, y) = (
        (p.x as f32 / s).floor() as i32,
        (p.y as f32 / s).floor() as i32,
    );
    match m {
        WM_NCHITTEST => return Some(frame_hit(a, (x, y), width, height) as isize),
        WM_PRINTCLIENT | WM_PAINT => {
            let printing = m == WM_PRINTCLIENT;
            let mut ps = zeroed();
            let dc = if printing {
                w as HDC
            } else {
                BeginPaint(hwnd, &mut ps)
            };
            if width >= 600 && height >= 380 {
                a.paint(dc, printing, r.right, r.bottom)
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
            a.text = None;
            a.thumbs.clear();
            return Some(0);
        }
        // A folder changed. Wait until nothing is held, open or being typed.
        WM_TIMER if w == 2 => {
            if a.dragging
                || a.drop_on.is_some()
                || a.press.is_some()
                || a.band.is_some()
                || a.mode == Some(Rename)
                || a.dialog.is_some()
                || a.menu.is_some()
                || a.busy
                || a.loading.is_some()
                || a.drag
                || a.found
            {
                return Some(0);
            }
            a.refresh();
            return Some(0);
        }
        WM_TIMER if w == 4 => {
            KillTimer(hwnd, 4);
            if a.deep && !a.query.trim().is_empty() {
                a.start_search()
            }
        }
        WM_APP => {
            if !a.poll() {
                return Some(0);
            }
            a.invalidate();
            return Some(0);
        }
        WM_DEVICECHANGE => {
            a.find_drives();
            return None;
        }
        // Only the clipboard of another program can end a pending cut.
        WM_ACTIVATE if w & 0xffff != 0 && !a.cut.is_empty() => {
            let (paths, cut) = clip::read(hwnd);
            if !cut || paths.iter().any(|p| !a.cut.contains(p)) {
                a.cut.clear()
            }
        }
        WM_MOUSEMOVE | WM_NCMOUSEMOVE => {
            if let Some(((px, py), _, _)) = a.press {
                if w & 1 != 0 && ((x - px).abs() >= 5 || (y - py).abs() >= 5) {
                    a.press = None;
                    ReleaseCapture();
                    a.dragging = true;
                    a.after = Some(After::Drag(a.paths()));
                    return Some(0);
                }
            }
            if a.mouse.0 < 0 {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if m == WM_NCMOUSEMOVE {
                    t.dwFlags |= TME_NONCLIENT
                }
                TrackMouseEvent(&mut t);
            }
            if a.slider.is_some() {
                a.mouse = (x, y);
                a.adjust()
            } else if a.marking {
                a.mouse = (x, y);
                a.field.point(x, true)
            } else if a.band.is_some() {
                a.mouse = (x, y);
                a.mark()
            } else if a.drag {
                a.mouse = (x, y);
                a.slide();
                a.touch(a.content(width, height));
                a.invalidate();
                return Some(0);
            } else {
                if a.menu.is_some() {
                    if let Some(m) = &mut a.menu {
                        a.dirty |= m.hot.take().is_some()
                    }
                }
                if a.hover((x, y)) || a.dirty {
                    a.invalidate()
                }
                return if m == WM_NCMOUSEMOVE { None } else { Some(0) };
            }
        }
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
            // Moving between the maximise button and the rest also ends up here.
            if a.hover((-1, -1)) {
                a.invalidate()
            }
            return Some(0);
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w == HTMAXBUTTON as usize => return Some(0),
        WM_NCLBUTTONUP if w == HTMAXBUTTON as usize => a.act(Max),
        WM_NCLBUTTONDOWN => {
            // Grabbing the title bar ends typing, like any click elsewhere.
            if a.mode.take().is_some() {
                a.dirty = true;
                a.invalidate()
            }
            return None;
        }
        WM_LBUTTONUP => {
            if let Some((_, n, keep)) = a.press.take() {
                ReleaseCapture();
                if keep {
                    a.select(n, false, false);
                    a.dirty = true;
                    a.invalidate()
                }
                return Some(0);
            }
            if a.band.is_some() {
                a.end_band()
            } else if a.slider.take().is_some() {
                a.save()
            } else if !a.drag && !a.marking {
                return Some(0);
            }
            a.drag = false;
            a.marking = false;
            ReleaseCapture();
        }
        WM_CAPTURECHANGED => {
            a.press = None;
            a.slider = None;
            a.drag = false;
            a.marking = false;
            a.band = None
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            a.mouse = (x, y);
            a.click(m)
        }
        WM_MOUSEWHEEL => {
            let turn = (w >> 16) as i16 as f32 / 120.;
            if a.chooser.is_some() {
                a.act(AppPage(turn < 0.))
            } else if a.dialog == Some(Peek) {
                let by = (-turn * 4.) as isize;
                a.info.top = a.info.top.saturating_add_signed(by)
            } else if a.dialog.is_some() {
                return Some(0);
            } else if a.menu.take().is_some() {
            } else if w & 8 != 0 {
                // Ctrl and the wheel change the size of the icons.
                let next = (a.view as i32 + turn.signum() as i32).clamp(0, 3) as u8;
                if next == a.view {
                    return Some(0);
                }
                a.act(View(next))
            } else if a.mouse.1 < 48 && a.mouse.1 >= 0 && a.tabs.len() > 1 {
                a.cycle(turn > 0.)
            } else if a.mouse.0 < LEFT - 8 {
                a.side -= (turn * 80.) as i32;
                a.touch([0, 48, LEFT, height - 48]);
                a.invalidate();
                return Some(0);
            } else {
                let limit = a.limit(width, height);
                a.scroll.to = (a.scroll.to - turn * 118.).clamp(0., limit);
                if !a.smooth {
                    a.scroll.v = a.scroll.to
                }
                a.touch(a.content(width, height));
                a.invalidate();
                return Some(0);
            }
        }
        WM_XBUTTONDOWN if a.dialog.is_none() => a.act(if w >> 16 == 1 { Back } else { Forward }),
        WM_KEYDOWN => a.key(w as _),
        WM_SYSKEYDOWN if matches!(w, 13 | 37 | 38 | 39 | 80 | 121) => a.key(w as _),
        WM_SYSCHAR if w == 13 || w == 80 || w == 112 => return Some(0),
        WM_CHAR if w >= 32 && w != 127 && !down(17) | down(18) => {
            // Characters beyond the basic plane arrive in two halves.
            thread_local! {static HIGH: std::cell::Cell<u16> = const { std::cell::Cell::new(0) };}
            let unit = w as u16;
            if (0xd800..0xdc00).contains(&unit) {
                HIGH.set(unit);
                return Some(0);
            }
            let pair = [HIGH.replace(0), unit];
            let units = if pair[0] == 0 { &pair[1..] } else { &pair[..] };
            match char::decode_utf16(units.iter().copied()).next() {
                Some(Ok(ch)) => a.char(ch),
                _ => return Some(0),
            }
        }
        WM_SETCURSOR if l & 0xffff == HTCLIENT as isize => {
            let text = a.under(a.mouse) == Caret;
            SetCursor(LoadCursorW(
                null_mut(),
                if text { IDC_IBEAM } else { IDC_ARROW },
            ));
            return Some(1);
        }
        WM_CLOSE if a.busy => {
            a.note = tr(
                "Poczekaj na zakończenie operacji",
                "Wait for the file operation to finish",
            )
            .into()
        }
        WM_CLOSE => {
            a.remember();
            return None;
        }
        WM_ENDSESSION if w != 0 => {
            a.remember();
            return Some(0);
        }
        WM_SIZE => (),
        _ => return None,
    }
    a.dirty = true;
    a.invalidate();
    Some(0)
}
unsafe fn create() -> HWND {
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
    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let (ww, wh) = ((1180 * dpi / 96).min(sw), (760 * dpi / 96).min(sh));
    let hwnd = CreateWindowExW(
        0,
        name.as_ptr(),
        wide("Szkło").as_ptr(),
        WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
        (sw - ww) / 2,
        (sh - wh) / 2,
        ww,
        wh,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return hwnd;
    }
    // Dark frame, no border line, rounded corners.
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
    hwnd
}
/// Wait for messages while idle. While something moves, draw one frame per refresh.
unsafe fn run(hwnd: HWND) {
    let mut msg: MSG = zeroed();
    let mut last: Option<std::time::Instant> = None;
    loop {
        let moving =
            IsIconic(hwnd) == 0 && APP.with(|c| c.borrow().as_ref().is_some_and(|a| a.moving()));
        if !moving {
            last = None;
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                return;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            continue;
        }
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                return;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let now = std::time::Instant::now();
        let dt = last.map_or(0.008, |t| (now - t).as_secs_f32().min(0.05));
        last = Some(now);
        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.tick(dt);
                a.invalidate()
            }
        });
        UpdateWindow(hwnd);
        // Without a compositor there is nothing to wait for, so pace the frames here.
        if DwmFlush() < 0 || now.elapsed().as_millis() < 3 {
            thread::sleep(std::time::Duration::from_millis(7).saturating_sub(now.elapsed()))
        }
    }
}
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--icon-worker")) {
        thumbs::worker();
        return;
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        windows_sys::Win32::System::Ole::OleInitialize(null());
        let hwnd = create();
        if hwnd.is_null() {
            return;
        }
        let app = App::new(hwnd, true);
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        if drag::register(hwnd).is_err() {
            APP.with(|cell| {
                cell.borrow_mut().as_mut().unwrap().note =
                    tr("Przeciąganie niedostępne", "Drag and drop unavailable").into()
            })
        }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        run(hwnd);
        // Ends the background helpers before the process goes away.
        let app = APP.with(|cell| cell.borrow_mut().take());
        drop(app);
        windows_sys::Win32::System::Ole::OleUninitialize();
    }
}
#[cfg(test)]
mod tests;

//! The floating picture that follows dragged files.
use super::*;
use windows::core::{implement, BOOL as WinBool, HRESULT};
use windows::Win32::{
    Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS},
    System::{
        Ole::{IDropSource, IDropSource_Impl, DROPEFFECT},
        SystemServices::MODIFIERKEYS_FLAGS,
    },
};

const W: i32 = 278;
const H: i32 = 68;
enum Face {
    Image(std::rc::Rc<Bitmap>),
    Art(usize),
    Symbol(Sym),
}
pub struct Preview {
    window: HWND,
    canvas: Canvas,
    name: String,
    count: usize,
    face: Face,
    scale: f32,
    last: Option<(i32, i32, u32)>,
}
impl Preview {
    pub unsafe fn new(owner: HWND, paths: &[PathBuf]) -> Option<Self> {
        let first = paths.first()?;
        let scale = GetDpiForWindow(owner).max(96) as f32 / 96.;
        let canvas = Canvas::new(
            null_mut(),
            (W as f32 * scale).round() as i32,
            (H as f32 * scale).round() as i32,
            scale,
            Text::new(scale)?,
        )?;
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            wide("STATIC").as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if window.is_null() {
            return None;
        }
        let face = APP
            .with(|cell| {
                let mut borrow = cell.try_borrow_mut().ok()?;
                let app = borrow.as_mut()?;
                let i = app.items.get(*app.sel.first()?)?;
                let key = thumbs::Key::Ext(if i.dir { "/".into() } else { i.ext.clone() });
                Some(match app.style.icons {
                    1 => Face::Image(app.thumbs.get(key)?),
                    2 => Face::Symbol(peek::symbol(i)),
                    _ => return None,
                })
            })
            .unwrap_or_else(|| Face::Art(art::kind(&extension(first), first.is_dir(), false)));

        Some(Self {
            face,
            window,
            canvas,
            scale,
            name: label(first),
            count: paths.len(),
            last: None,
        })
    }
    fn draw(&mut self, mode: u32) {
        let c = &mut self.canvas;
        c.clear();
        let all = [0, 0, W, H];
        c.fade2(all, 0xf22b303b, 0xf21a1d25, 18);
        c.rim(all, 18, 0.7);
        match &self.face {
            Face::Image(m) => {
                c.picture(m, [14, 14, 40, 40], 0);
            }
            Face::Art(kind) => c.art(*kind, 14, 14, 40, 256),
            Face::Symbol(s) => c.sym([14, 14, 40, 40], *s, 30, WHITE),
        }
        let (sym, action) = match mode {
            1 => (Sym::Copy, tr("Kopiuj", "Copy")),
            2 => (Sym::Next, tr("Przenieś", "Move")),
            _ => (
                Sym::Close,
                tr("Brak możliwości upuszczenia", "Can't drop here"),
            ),
        };
        let badge = if self.count > 1 { 48 } else { 0 };
        c.txt([68, 9, W - 80 - badge, 26], &self.name, BOLD, WHITE, 0);
        if badge > 0 {
            c.rect([W - 55, 12, 43, 22], 0x40ffffff, 11);
            c.txt(
                [W - 55, 12, 43, 22],
                &self.count.to_string(),
                SMALL,
                WHITE,
                1,
            )
        }
        c.sym([66, 35, 20, 24], sym, 14, DIM);
        c.txt([90, 35, W - 100, 24], action, SMALL, DIM, 0);
    }
    unsafe fn position(&mut self, p: POINT, mode: u32) {
        let px = |v: i32| (v as f32 * self.scale).round() as i32;
        let (mut x, mut y) = (p.x + px(16), p.y + px(22));
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            if x + px(W) > mi.rcWork.right {
                x = p.x - px(W + 14)
            }
            if y + px(H) > mi.rcWork.bottom {
                y = p.y - px(H + 14)
            }
        }
        if self.last == Some((x, y, mode)) {
            return;
        }
        if self.last.map(|t| t.2) != Some(mode) {
            self.draw(mode);
            self.canvas.layer(self.window, x, y);
        } else {
            SetWindowPos(
                self.window,
                null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            );
        }
        if self.last.is_none() {
            ShowWindow(self.window, SW_SHOWNOACTIVATE);
        }
        self.last = Some((x, y, mode));
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
    }
}
#[implement(IDropSource)]
struct Source {
    preview: RefCell<Option<Preview>>,
}
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: WinBool, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() || keys.0 & 1 == 0 {
            if let Ok(mut view) = self.preview.try_borrow_mut() {
                view.take();
            }
            return if escape.as_bool() {
                DRAGDROP_S_CANCEL
            } else {
                DRAGDROP_S_DROP
            };
        }
        HRESULT(0)
    }
    fn GiveFeedback(&self, effect: DROPEFFECT) -> HRESULT {
        unsafe {
            if let Ok(mut view) = self.preview.try_borrow_mut() {
                if let Some(view) = view.as_mut() {
                    let mut p = zeroed();
                    if GetCursorPos(&mut p) != 0 {
                        view.position(p, effect.0 & 3)
                    }
                }
            }
        }
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}
pub unsafe fn source(hwnd: HWND, paths: &[PathBuf]) -> IDropSource {
    Source {
        preview: RefCell::new(Preview::new(hwnd, paths)),
    }
    .into()
}
#[cfg(test)]
pub unsafe fn check(file: &Path) {
    let mut preview = Preview::new(null_mut(), &[file.to_owned(), file.to_owned()]).unwrap();
    preview.draw(1);
    assert!(preview.canvas.layer(preview.window, 0, 0));
    let first = preview.canvas.pixels();
    assert_eq!(first[3], 0);
    assert!(first[((W * H / 2 + 40) * 4 + 3) as usize] > 200);
    if let Some(p) = std::env::var_os("SZKLO_DRAG_FRAME") {
        fs::write(p, &first).unwrap()
    }
    preview.draw(2);
    assert!(preview.canvas.layer(preview.window, 0, 0));
    assert!(first != preview.canvas.pixels());
}

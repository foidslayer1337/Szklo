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
pub struct Preview {
    window: HWND,
    canvas: Canvas,
    name: String,
    count: usize,
    icon: Option<icons::Icon>,
    embedded: Option<usize>,
    symbol: &'static str,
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
            (-1, -1),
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
        let (mode, kind, symbol, icon) = APP
            .with(|cell| {
                let mut borrow = cell.try_borrow_mut().ok()?;
                let app = borrow.as_mut()?;
                let i = app.items.get(*app.sel.first()?)?;
                if i.path != *first {
                    return None;
                }
                let icon = app
                    .icons
                    .as_mut()
                    .and_then(|cache| cache.get(i))
                    .and_then(|h| icons::Icon::duplicate(h));
                Some((
                    app.style.icons,
                    builtin::kind(&i.ext, i.dir, false),
                    glyph(i),
                    icon,
                ))
            })
            .unwrap_or_else(|| {
                let ext = first
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                (
                    0,
                    builtin::kind(&ext, first.is_dir(), false),
                    "\u{e7c3}",
                    None,
                )
            });

        Some(Self {
            embedded: (mode == 0 || (mode == 1 && icon.is_none())).then_some(kind),
            symbol,
            window,
            canvas,
            scale,
            icon,
            name: label(first),
            count: paths.len(),
            last: None,
        })
    }
    unsafe fn draw(&mut self, mode: u32) {
        let c = &mut self.canvas;
        c.begin(false, (-1, -1));
        c.rect([0, 0, W, H], 0x222222, 15);
        c.rect([9, 9, 50, 50], 0x353535, 11);
        if !self.embedded.is_some_and(|id| c.embedded(id, 17, 17, 34))
            && !self
                .icon
                .as_ref()
                .is_some_and(|i| c.icon(i.handle(), 17, 17, 34))
        {
            c.txt([9, 9, 50, 50], self.symbol, 3, WHITE, 1)
        }
        let (symbol, action) = match mode {
            1 => ("\u{e8c8}", tr("Kopiuj", "Copy")),
            2 => ("\u{e72a}", tr("Przenieś", "Move")),
            _ => (
                "\u{e8de}",
                tr("Brak możliwości upuszczenia", "Can't drop here"),
            ),
        };
        let badge = if self.count > 1 { 48 } else { 0 };
        c.txt([71, 7, W - 83 - badge, 27], &self.name, 2, WHITE, 0);
        if badge > 0 {
            c.rect([W - 53, 9, 43, 23], 0x555555, 11);
            c.txt([W - 53, 9, 43, 23], &self.count.to_string(), 1, WHITE, 1)
        }
        c.txt([70, 33, 18, 26], symbol, 5, DIM, 1);
        c.txt([93, 33, W - 100, 26], action, 1, DIM, 0);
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
    let first = preview.canvas.pixels().to_vec();
    assert_eq!(first[3], 0);
    assert_eq!(first[((W * H / 2 + 40) * 4 + 3) as usize], 255);
    if let Some(p) = std::env::var_os("SZKLO_DRAG_FRAME") {
        fs::write(p, &first).unwrap()
    }
    preview.draw(2);
    assert!(preview.canvas.layer(preview.window, 0, 0));
    assert!(first != preview.canvas.pixels());
}

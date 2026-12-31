//! Drag and drop through OLE.
use super::*;
use windows::Win32::{
    Foundation::POINT as ShellPoint,
    System::Com::{CoCreateInstance as create_helper, CLSCTX_INPROC_SERVER as INPROC},
    UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper},
};
fn point(p: &POINTL) -> ShellPoint {
    ShellPoint { x: p.x, y: p.y }
}
use windows::{
    core::{implement, Ref, Result, PCWSTR},
    Win32::{
        Foundation::{HWND as Window, POINTL},
        System::{Com::IDataObject, Ole::*, SystemServices::MODIFIERKEYS_FLAGS as Keys},
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, ILCreateFromPathW, IShellFolder, IShellItemArray,
            SHCreateShellItemArrayFromIDLists, SHGetDesktopFolder,
        },
    },
};
pub(super) struct Id(pub *const ITEMIDLIST);
impl Id {
    pub unsafe fn new(path: &Path) -> Result<Self> {
        let id = ILCreateFromPathW(PCWSTR(wide(path).as_ptr()));
        if id.is_null() {
            Err(windows::core::Error::empty())
        } else {
            Ok(Self(id))
        }
    }
}
impl Drop for Id {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(self.0.cast()) }
    }
}
pub(super) unsafe fn array(paths: &[PathBuf]) -> Result<IShellItemArray> {
    let ids = paths
        .iter()
        .map(|p| Id::new(p))
        .collect::<Result<Vec<_>>>()?;
    let raw = ids.iter().map(|i| i.0).collect::<Vec<_>>();
    SHCreateShellItemArrayFromIDLists(&raw)
}
pub(super) unsafe fn object(paths: &[PathBuf]) -> Result<IDataObject> {
    array(paths)?.BindToHandler(None, &BHID_DataObject)
}
unsafe fn folder(hwnd: HWND, p: &Path) -> Result<IDropTarget> {
    let id = Id::new(p)?;
    let f: IShellFolder = SHGetDesktopFolder()?.BindToObject(id.0, None)?;
    f.CreateViewObject(Window(hwnd))
}
pub unsafe fn start(hwnd: HWND, paths: &[PathBuf]) -> Result<()> {
    let data = object(paths)?;
    let source = preview::source(hwnd, paths);
    let mut effect = DROPEFFECT_NONE;
    DoDragDrop(
        &data,
        &source,
        DROPEFFECT_COPY | DROPEFFECT_MOVE,
        &mut effect,
    )
    .ok()?;
    Ok(())
}
impl App {
    pub fn destination(&self, point: (i32, i32)) -> Option<(Act, PathBuf)> {
        if self.dialog.is_some() || self.menu.is_some() || self.busy {
            return None;
        }
        let a = self
            .hits
            .iter()
            .rev()
            .find(|(b, _)| inside(*b, point))
            .map(|(_, a)| *a)
            .unwrap_or(Empty);
        match a {
            Tab(n) | CloseTab(n) if n < self.tabs.len() => {
                Some((Tab(n), self.tab_path(n).to_owned()))
            }
            Pin(n) => Some((a, self.pins.get(n)?.clone())),
            Drive(n) => Some((a, self.drives.get(n)?.path.clone())),
            Crumb(n) => Some((a, self.crumbs().get(n)?.clone())),
            Up => Some((Up, self.path.parent()?.to_owned())),
            Row(n) if self.items.get(n)?.dir => Some((a, self.items[n].path.clone())),
            Row(_) | Empty | Address | Idle | Sort(_) if point.0 >= LEFT && point.1 >= 48 => {
                Some((Address, self.path.clone()))
            }
            _ => None,
        }
        .filter(|(_, path)| !path.as_os_str().is_empty() && !path.starts_with(BIN))
    }
}
#[derive(Default)]
struct State {
    data: Option<IDataObject>,
    path: Option<PathBuf>,
    target: Option<IDropTarget>,
}
#[implement(IDropTarget)]
struct Router {
    helper: std::cell::OnceCell<Option<IDropTargetHelper>>,
    external: std::cell::Cell<bool>,
    hwnd: Window,
    state: RefCell<State>,
}
impl Router_Impl {
    unsafe fn visual(&self) -> Option<&IDropTargetHelper> {
        self.helper
            .get_or_init(|| create_helper(&CLSID_DragDropHelper, None, INPROC).ok())
            .as_ref()
    }
    unsafe fn highlight(&self, pt: Option<&POINTL>) -> Option<PathBuf> {
        APP.with(|app| {
            let mut borrow = app.try_borrow_mut().ok()?;
            let a = borrow.as_mut()?;
            let dest = pt.and_then(|pt| {
                let mut p = POINT { x: pt.x, y: pt.y };
                ScreenToClient(a.hwnd, &mut p);
                let mut r = zeroed();
                GetClientRect(a.hwnd, &mut r);
                if p.x < 0 || p.y < 0 || p.x >= r.right || p.y >= r.bottom {
                    return None;
                }
                a.destination(((p.x as f32 / a.scale) as i32, (p.y as f32 / a.scale) as i32))
            });
            let hit = dest.as_ref().map(|v| v.0);
            if hit != a.drop_on {
                a.drop_on = hit;
                a.dirty = true;
                InvalidateRect(a.hwnd, null(), 0);
            }
            if let Some(p) = pt {
                a.creep(p.y)
            }
            dest.map(|d| d.1)
        })
    }
    unsafe fn route(&self, k: Keys, p: &POINTL, e: *mut DROPEFFECT, finish: bool) -> Result<()> {
        let Ok(mut state) = self.state.try_borrow_mut() else {
            *e = DROPEFFECT_NONE;
            return Ok(());
        };
        let path = self.highlight(Some(p));
        let allowed = *e;
        *e = DROPEFFECT_NONE;
        let changed = state.path != path;
        if changed {
            if let Some(old) = state.target.take() {
                let _ = old.DragLeave();
            }
            state.target = path
                .as_ref()
                .and_then(|path| folder(self.hwnd.0, path).ok());
            state.path = path;
        }
        if let (Some(t), Some(data)) = (&state.target, &state.data) {
            *e = allowed;
            if changed {
                t.DragEnter(data, k, *p, e)?;
            }
            if finish {
                // Files dragged within Szkło go through its own history, so Undo knows them.
                let ours = APP.with(|cell| {
                    let mut borrow = cell.try_borrow_mut().ok()?;
                    let a = borrow.as_mut().filter(|a| a.dragging && !a.busy)?;
                    let cut = match (*e).0 & 3 {
                        1 => false,
                        2 => true,
                        _ => return None,
                    };
                    let (paths, dir) = (a.paths(), state.path.clone()?);
                    a.work(ops::Op::Transfer { paths, dir, cut }, Way::Run);
                    Some(())
                });
                if ours.is_some() {
                    let _ = t.DragLeave();
                    *e = DROPEFFECT_NONE;
                    return Ok(());
                }
                *e = allowed;
                t.Drop(data, k, *p, e)?;
            } else if !changed {
                t.DragOver(k, *p, e)?;
            }
        }
        Ok(())
    }
}
impl IDropTarget_Impl for Router_Impl {
    fn DragEnter(
        &self,
        d: Ref<IDataObject>,
        k: Keys,
        p: &POINTL,
        e: *mut DROPEFFECT,
    ) -> Result<()> {
        *self
            .state
            .try_borrow_mut()
            .map_err(|_| windows::core::Error::empty())? = State {
            data: Some(d.ok()?.clone()),
            ..Default::default()
        };
        unsafe {
            self.route(k, p, e, false)?;
            self.external.set(APP.with(|cell| {
                cell.try_borrow()
                    .is_ok_and(|s| s.as_ref().is_some_and(|a| !a.dragging))
            }));
            if self.external.get() {
                if let Some(h) = self.visual() {
                    let _ = h.DragEnter(self.hwnd, d.ok()?, &point(p), *e);
                }
            }
            Ok(())
        }
    }
    fn DragOver(&self, k: Keys, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            self.route(k, p, e, false)?;
            if self.external.get() {
                if let Some(h) = self.visual() {
                    let _ = h.DragOver(&point(p), *e);
                }
            }
            Ok(())
        }
    }
    fn DragLeave(&self) -> Result<()> {
        unsafe {
            if self.external.replace(false) {
                if let Some(h) = self.visual() {
                    let _ = h.DragLeave();
                }
            }
            self.highlight(None);
            if let Ok(mut s) = self.state.try_borrow_mut() {
                if let Some(t) = s.target.take() {
                    let _ = t.DragLeave();
                }
                *s = State::default()
            }
            Ok(())
        }
    }
    fn Drop(&self, d: Ref<IDataObject>, k: Keys, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let result = self.route(k, p, e, true);
            if self.external.replace(false) {
                if let (Some(h), Ok(data)) = (self.visual(), d.ok()) {
                    let _ = h.Drop(data, &point(p), *e);
                }
            }
            self.highlight(None);
            if let Ok(mut s) = self.state.try_borrow_mut() {
                *s = State::default()
            }
            result
        }
    }
}
pub unsafe fn register(hwnd: HWND) -> Result<()> {
    let target: IDropTarget = Router {
        helper: std::cell::OnceCell::new(),
        external: std::cell::Cell::new(false),
        hwnd: Window(hwnd),
        state: RefCell::default(),
    }
    .into();
    RegisterDragDrop(Window(hwnd), &target)
}
pub unsafe fn revoke(hwnd: HWND) {
    let _ = RevokeDragDrop(Window(hwnd));
}
#[cfg(test)]
pub unsafe fn probe(path: &Path, file: &Path) -> Result<()> {
    let data = object(&[file.to_owned()])?;
    let target = folder(null_mut(), path)?;
    let mut e = DROPEFFECT_COPY;
    target.DragEnter(&data, Keys(9), POINTL::default(), &mut e)?;
    assert_eq!(e, DROPEFFECT_COPY);
    target.Drop(&data, Keys(8), POINTL::default(), &mut e)?;
    for _ in 0..100 {
        if path.join("test.txt").exists() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(20))
    }
    assert_eq!(fs::read(path.join("test.txt")).unwrap(), b"drag");
    assert!(file.exists());
    Ok(())
}

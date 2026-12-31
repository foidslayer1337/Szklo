//! Windows Shell services: opening files, the native context menu, shortcuts and terminals.
use super::*;
use windows::{
    core::{Interface, Result, PCSTR, PCWSTR},
    Win32::{
        Foundation::{HWND as Window, LPARAM, WPARAM},
        System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
        UI::{
            Shell::{
                BHID_SFUIObject, IContextMenu, IContextMenu2, IContextMenu3, IShellFolder,
                IShellLinkW, SHGetDesktopFolder, ShellLink, CMF_EXPLORE, CMF_EXTENDEDVERBS,
                CMINVOKECOMMANDINFO,
            },
            WindowsAndMessaging::HMENU as Menu,
        },
    },
};

pub unsafe fn open(hwnd: HWND, path: &Path, verb: Option<&str>) -> bool {
    let verb = verb.map(wide);
    ShellExecuteW(
        hwnd,
        verb.as_ref().map_or(null(), |v| v.as_ptr()),
        wide(path).as_ptr(),
        null(),
        path.parent().map(wide).map_or(null(), |v| v.as_ptr()),
        SW_SHOWNORMAL,
    ) as usize
        > 32
}
pub unsafe fn shortcut(target: &Path, to: &Path) -> Result<()> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    link.SetPath(PCWSTR(wide(target).as_ptr()))?;
    if let Some(p) = target.parent() {
        link.SetWorkingDirectory(PCWSTR(wide(p).as_ptr()))?
    }
    link.cast::<IPersistFile>()?
        .Save(PCWSTR(wide(to).as_ptr()), true)
}
/// The folder a shortcut points at, so it opens here and not in Explorer.
pub unsafe fn folder_link(path: &Path) -> Option<PathBuf> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    link.cast::<IPersistFile>()
        .ok()?
        .Load(PCWSTR(wide(path).as_ptr()), STGM_READ)
        .ok()?;
    let mut buf = [0u16; 1024];
    link.GetPath(&mut buf, null_mut(), 0).ok()?;
    let len = buf.iter().position(|&c| c == 0)?;
    let target = PathBuf::from(std::ffi::OsString::from_wide(&buf[..len]));
    target.is_dir().then_some(target)
}
pub fn terminal(dir: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    let run = |exe: &str, args: &[&std::ffi::OsStr]| {
        std::process::Command::new(exe)
            .args(args)
            .current_dir(dir)
            .creation_flags(0x10)
            .spawn()
            .is_ok()
    };
    run("wt.exe", &["-d".as_ref(), dir.as_os_str()])
        || run("powershell.exe", &["-NoExit".as_ref()])
        || run("cmd.exe", &[])
}
pub fn new_window(path: &Path) -> bool {
    std::env::current_exe().is_ok_and(|exe| {
        let mut c = std::process::Command::new(exe);
        c.arg("--new");
        if !path.as_os_str().is_empty() {
            c.arg(path);
        }
        c.spawn().is_ok()
    })
}
/// The property sheet of Windows, with its Security and Details tabs.
pub unsafe fn properties(hwnd: HWND, paths: &[PathBuf]) -> bool {
    if let [one] = paths {
        return SHObjectProperties(hwnd, SHOP_FILEPATH as u32, wide(one).as_ptr(), null()) != 0;
    }
    drag::object(paths)
        .and_then(|d| windows::Win32::UI::Shell::SHMultiFileProperties(&d, 0))
        .is_ok()
}
thread_local! {
    /// Shell extensions draw and fill their submenus through the owner window.
    static MENU: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}
pub unsafe fn menu_message(m: u32, w: usize, l: isize) -> Option<isize> {
    let menu = MENU.with(|c| c.try_borrow().ok()?.clone())?;
    if let Ok(m3) = menu.cast::<IContextMenu3>() {
        let mut out = windows::Win32::Foundation::LRESULT(0);
        return m3
            .HandleMenuMsg2(m, WPARAM(w), LPARAM(l), Some(&mut out))
            .ok()
            .map(|_| out.0);
    }
    menu.cast::<IContextMenu2>()
        .ok()?
        .HandleMenuMsg(m, WPARAM(w), LPARAM(l))
        .ok()
        .map(|_| 0)
}
/// Show the full Windows menu for files, or for the background of a folder.
pub unsafe fn native_menu(hwnd: HWND, paths: &[PathBuf], dir: &Path) -> Result<()> {
    let menu: IContextMenu = if paths.is_empty() {
        let id = drag::Id::new(dir)?;
        let f: IShellFolder = SHGetDesktopFolder()?.BindToObject(id.0, None)?;
        f.CreateViewObject(Window(hwnd))?
    } else {
        drag::array(paths)?.BindToHandler(None, &BHID_SFUIObject)?
    };
    let popup = CreatePopupMenu();
    if popup.is_null() {
        return Err(windows::core::Error::empty());
    }
    let mut flags = CMF_EXPLORE;
    if down(16) {
        flags |= CMF_EXTENDEDVERBS
    }
    if let Err(e) = menu.QueryContextMenu(Menu(popup), 0, 1, 0x7fff, flags).ok() {
        DestroyMenu(popup);
        return Err(e);
    }
    let mut p = zeroed();
    GetCursorPos(&mut p);
    MENU.with(|c| *c.borrow_mut() = Some(menu.clone()));
    let pick = TrackPopupMenuEx(
        popup,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        hwnd,
        null(),
    );
    MENU.with(|c| *c.borrow_mut() = None);
    let mut result = Ok(());
    if pick > 0 {
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd: Window(hwnd),
            lpVerb: PCSTR((pick - 1) as usize as *const u8),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        result = menu.InvokeCommand(&info)
    }
    DestroyMenu(popup);
    result
}

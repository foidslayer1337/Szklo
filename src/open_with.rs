use super::*;
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{IAssocHandler, SHAssocEnumHandlers, ASSOC_FILTER_NONE};
use windows_sys::Win32::UI::Controls::Dialogs::*;

const PAGE: usize = 6;
pub(super) struct Chooser {
    pub id: u64,
    path: PathBuf,
    names: Vec<String>,
    choice: Sender<usize>,
    loading: bool,
    focus: usize,
    first: usize,
}
unsafe fn handlers(path: &Path) -> Vec<(String, IAssocHandler)> {
    let mut list = Vec::new();
    let Some(ext) = path.extension() else {
        return list;
    };
    let mut key = std::ffi::OsString::from(".");
    key.push(ext);
    let Ok(iter) = SHAssocEnumHandlers(PCWSTR(wide(key).as_ptr()), ASSOC_FILTER_NONE) else {
        return list;
    };
    for _ in 0..128 {
        let mut slot = [None];
        if iter.Next(&mut slot, None).is_err() {
            break;
        }
        let Some(app) = slot[0].take() else { break };
        let Ok(ptr) = app.GetUIName() else { continue };
        if ptr.is_null() {
            continue;
        }
        let name = String::from_utf16_lossy(ptr.as_wide());
        CoTaskMemFree(ptr.0.cast());
        let name = name.trim();
        if !name.is_empty() && !list.iter().any(|(s, _)| s.eq_ignore_ascii_case(name)) {
            list.push((name.to_owned(), app))
        }
    }
    list
}
// Keep Shell interfaces in the apartment that created them. Closing the
// chooser drops the sender and releases the handlers without polling.
fn discover(path: PathBuf, recent: Option<PathBuf>, id: u64, tx: Wake, rx: Receiver<usize>) {
    unsafe {
        if windows_sys::Win32::System::Ole::OleInitialize(null()) < 0 {
            let _ = tx.send(Event::Apps(id, vec![]));
            return;
        }
        {
            let apps = handlers(&path);
            let mut names: Vec<_> = apps.iter().map(|(n, _)| n.clone()).collect();
            if let Some(exe) = &recent {
                names.insert(
                    0,
                    format!(
                        "{}   ·   {}",
                        label(exe),
                        tr("Ostatnio używany", "Recently used")
                    ),
                );
            }
            let has_choices = !names.is_empty();
            if tx.send(Event::Apps(id, names)).is_ok() && has_choices {
                if let Ok(index) = rx.recv() {
                    if let Some(exe) = recent.as_ref().filter(|_| index == 0) {
                        if std::process::Command::new(exe.as_os_str())
                            .arg(&path)
                            .spawn()
                            .is_err()
                        {
                            let _ = tx.send(Event::LaunchFailed);
                        }
                    } else if let Some((_, app)) = apps.get(index - usize::from(recent.is_some())) {
                        if drag::object(&[path])
                            .and_then(|obj| app.Invoke(&obj))
                            .is_err()
                        {
                            let _ = tx.send(Event::LaunchFailed);
                        }
                    }
                }
            }
        }
        windows_sys::Win32::System::Ole::OleUninitialize();
    }
}
impl Chooser {
    pub fn ready(&mut self, names: Vec<String>) {
        self.names = names;
        self.loading = false;
    }
    pub fn current(&self) -> Act {
        if self.focus == self.names.len() {
            BrowseApp
        } else {
            UseApp(self.focus)
        }
    }
    fn page(&mut self, down: bool) {
        self.first = if down {
            (self.first + PAGE).min(self.names.len().saturating_sub(PAGE))
        } else {
            self.first.saturating_sub(PAGE)
        };
        self.focus = self.first;
    }
    fn step(&mut self, down: bool) {
        let count = self.names.len() + 1;
        self.focus = (self.focus + if down { 1 } else { count - 1 }) % count;
        if self.focus < self.names.len() {
            self.first = self
                .first
                .min(self.focus)
                .max((self.focus + 1).saturating_sub(PAGE));
        }
    }
    pub fn draw(&self, c: &mut Canvas, w: i32, h: i32) {
        let x = (w - 460) / 2;
        let y = (h - 414) / 2;
        c.rect([x - 1, y - 1, 462, 416], SEL, 16);
        c.rect([x, y, 460, 414], 0x222222, 15);
        c.txt(
            [x + 22, y + 10, 375, 37],
            tr("Otwórz za pomocą", "Open with"),
            4,
            WHITE,
            0,
        );
        c.button([x + 412, y + 12, 34, 33], "\u{e8bb}", "", Cancel, false);
        c.txt([x + 23, y + 46, 411, 26], &label(&self.path), 1, DIM, 0);
        c.rect([x + 19, y + 80, 422, 1], LINE, 0);
        if self.names.is_empty() {
            c.txt(
                [x + 16, y + 124, 428, 38],
                if self.loading {
                    tr("Wyszukiwanie aplikacji…", "Finding apps…")
                } else {
                    tr("Brak powiązanych aplikacji", "No associated apps")
                },
                0,
                DIM,
                1,
            );
        }
        for (i, name) in self.names.iter().enumerate().skip(self.first).take(PAGE) {
            let top = y + 89 + (i - self.first) as i32 * 39;
            c.button(
                [x + 12, top, 436, 37],
                "\u{e737}",
                name,
                UseApp(i),
                self.focus == i,
            );
        }
        if self.names.len() > PAGE {
            c.button(
                [x + 14, y + 326, 34, 30],
                "\u{e70e}",
                "",
                AppPage(false),
                false,
            );
            c.button(
                [x + 412, y + 326, 34, 30],
                "\u{e70d}",
                "",
                AppPage(true),
                false,
            );
            c.txt(
                [x + 60, y + 326, 340, 30],
                &format!(
                    "{} – {}  /  {}",
                    self.first + 1,
                    (self.first + PAGE).min(self.names.len()),
                    self.names.len()
                ),
                1,
                DIM,
                1,
            );
        }
        c.rect([x + 19, y + 359, 422, 1], LINE, 0);
        c.button(
            [x + 12, y + 366, 436, 38],
            "\u{e8e5}",
            tr("Wybierz program z dysku…", "Choose an app from disk…"),
            BrowseApp,
            self.current() == BrowseApp,
        );
    }
}
unsafe fn browse(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let title = wide(tr("Wybierz aplikację", "Choose an app"));
    let filter = wide(tr(
        "Programy (*.exe)\0*.exe\0",
        "Applications (*.exe)\0*.exe\0",
    ));
    let mut picker: OPENFILENAMEW = zeroed();
    picker.lStructSize = size_of::<OPENFILENAMEW>() as _;
    picker.hwndOwner = owner;
    picker.lpstrTitle = title.as_ptr();
    picker.lpstrFilter = filter.as_ptr();
    picker.lpstrFile = buf.as_mut_ptr();
    picker.nMaxFile = buf.len() as _;
    picker.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
    if GetOpenFileNameW(&mut picker) == 0 {
        return None;
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(
        &buf[..buf.iter().position(|c| *c == 0)?],
    ));
    (path.is_absolute() && path.extension()?.eq_ignore_ascii_case("exe")).then_some(path)
}
impl App {
    pub unsafe fn app_action(&mut self, a: Act) {
        match a {
            OpenWith => {
                if self.sel.len() != 1 {
                    return;
                }
                let Some(item) = self
                    .items
                    .get(*self.sel.first().unwrap())
                    .filter(|i| !i.dir)
                else {
                    return;
                };
                let path = item.path.clone();
                self.prop += 1;
                let id = self.prop;
                let (choice, rx) = channel();
                self.note.clear();
                self.dialog = Some(OpenWith);
                self.chooser = Some(Chooser {
                    id,
                    path: path.clone(),
                    names: vec![],
                    choice,
                    loading: true,
                    focus: 0,
                    first: 0,
                });
                let tx = self.tx.clone();
                let recent = path
                    .extension()
                    .and_then(|ext| self.recent_apps.get(&ext.to_ascii_lowercase()))
                    .cloned();
                thread::spawn(move || discover(path, recent, id, tx, rx));
            }
            AppPage(down) => {
                if let Some(p) = &mut self.chooser {
                    p.page(down)
                }
            }
            AppStep(down) => {
                if let Some(p) = &mut self.chooser {
                    p.step(down)
                }
            }
            UseApp(i) => {
                if let Some(p) = self.chooser.take() {
                    self.dialog = None;
                    if p.choice.send(i).is_err() {
                        self.note = tr("Aplikacja niedostępna", "App unavailable").into()
                    }
                }
            }
            BrowseApp => {
                if let Some(p) = &self.chooser {
                    if let Some(exe) = browse(self.hwnd) {
                        if std::process::Command::new(&exe)
                            .arg(&p.path)
                            .spawn()
                            .is_err()
                        {
                            self.note =
                                tr("Nie można uruchomić programu", "Cannot start app").into()
                        } else if let Some(ext) = p.path.extension() {
                            if self.recent_apps.len() >= 32 {
                                self.recent_apps.clear()
                            }
                            self.recent_apps.insert(ext.to_ascii_lowercase(), exe);
                        }
                        self.chooser = None;
                        self.dialog = None;
                    }
                }
            }
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choose_and_scroll() {
        let (choice, rx) = channel();
        let mut p = Chooser {
            id: 1,
            path: "report.txt".into(),
            names: vec![],
            choice,
            loading: true,
            focus: 0,
            first: 0,
        };
        assert!(p.current() == BrowseApp);
        p.ready((0..10).map(|i| format!("Editor {i}")).collect());
        p.page(true);
        assert_eq!(p.first, 4);
        p.page(false);
        assert_eq!(p.first, 0);
        for _ in 0..9 {
            p.step(true)
        }
        assert_eq!(p.first, 4);
        assert!(p.current() == UseApp(9));
        p.step(true);
        assert!(p.current() == BrowseApp);
        p.step(true);
        assert!(p.current() == UseApp(0));
        assert_eq!(p.first, 0);
        p.step(false);
        assert!(p.current() == BrowseApp);
        drop(p);
        assert!(rx.recv().is_err());
    }
    #[test]
    fn shell_apps() {
        unsafe {
            assert!(windows_sys::Win32::System::Ole::OleInitialize(null()) >= 0);
            assert!(handlers(Path::new("LICENSE")).is_empty());
            let names: Vec<_> = handlers(Path::new("report.txt"))
                .into_iter()
                .map(|(name, _)| name)
                .collect();
            println!("Text handlers: {names:?}");
            assert!(!names.is_empty());
            assert_eq!(
                names
                    .iter()
                    .map(|n| n.to_ascii_lowercase())
                    .collect::<BTreeSet<_>>()
                    .len(),
                names.len()
            );
            windows_sys::Win32::System::Ole::OleUninitialize();
        }
    }
}

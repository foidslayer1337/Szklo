use super::*;
use std::{
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// The language and the listing generation belong to the whole process.
static ONE: Mutex<()> = Mutex::new(());
fn alone() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}
/// A folder that disappears with the test.
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let nanos = chrono::Local::now().timestamp_nanos_opt().unwrap();
        let p = std::env::temp_dir().join(format!("szklo-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, data).unwrap();
        p
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(self.0.with_extension("cfg"));
    }
}
/// Wine lacks parts of the Shell, among them the contents of the Recycle Bin.
pub fn wine() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
    }
}
unsafe fn app(t: &Temp) -> App {
    EN.store(false, Ordering::Relaxed);
    let mut a = App::new(null_mut(), true);
    EN.store(false, Ordering::Relaxed);
    a.config = t.0.with_extension("cfg").join("ustawienia.txt");
    a.style = Style::default();
    a.blur = true;
    (a.hidden, a.sizes, a.pane, a.view) = (false, false, false, 0);
    a.pins = vec![t.0.clone()];
    a
}
fn settle(a: &mut App) {
    for _ in 0..600 {
        a.poll();
        if a.loading.is_none() && !a.busy {
            return;
        }
        thread::sleep(Duration::from_millis(5))
    }
    panic!("still busy")
}
fn open(a: &mut App, p: &Path) {
    a.go(p.to_owned());
    settle(a)
}
fn names(a: &App) -> Vec<&str> {
    a.indices
        .iter()
        .map(|&n| a.items[n].name.as_str())
        .collect()
}
struct Screen(HDC);
impl Screen {
    fn new() -> Self {
        Self(unsafe { CreateCompatibleDC(null_mut()) })
    }
    fn frame(&self, a: &mut App, w: i32, h: i32) -> Vec<u8> {
        unsafe { a.paint(self.0, false, w, h) }
        a.canvas.as_mut().unwrap().pixels()
    }
    /// The damage recorded so far must lead to the same picture as painting everything.
    fn check(&self, a: &mut App, what: &str) {
        let (w, h) = (1180, 760);
        assert!(!a.dirty, "{what} repaints everything");
        let some = self.frame(a, w, h);
        a.dirty = true;
        let all = self.frame(a, w, h);
        if let Some(n) = some.iter().zip(&all).position(|(a, b)| a != b) {
            panic!("{what}: pixel {},{}", n as i32 / 4 % w, n as i32 / 4 / w)
        }
    }
    fn same(&self, a: &mut App, before: &[u8], what: &str) {
        let now = self.frame(a, 1180, 760);
        if let Some(n) = now.iter().zip(before).position(|(a, b)| a != b) {
            panic!("{what}: pixel {},{}", n / 4 % 1180, n / 4 / 1180)
        }
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.0);
        }
    }
}

#[test]
fn file_names() {
    for name in ["..", ".", "a/b", "x.", "a:b", "", "con", "LPT1.txt", "a "] {
        assert!(!valid(name), "{name:?}")
    }
    for name in ["Łódź 2026.txt", ".gitignore", "console.txt"] {
        assert!(valid(name), "{name:?}")
    }
    let t = Temp::new("free");
    assert_eq!(free_name(&t.0, "a.txt"), t.0.join("a.txt"));
    t.file("a.txt", b"");
    assert_eq!(free_name(&t.0, "a.txt"), t.0.join("a (2).txt"));
    t.file(".env", b"");
    assert_eq!(free_name(&t.0, ".env"), t.0.join(".env (2)"));
}
#[test]
fn queries() {
    let hit = |q: &str, name: &str| Query::new(q).matches(name);
    assert!(hit("PRÓBA 1", "Moja próba nr 1.txt"));
    assert!(hit("*.png", "Zdjęcie.PNG"));
    assert!(!hit("*.png", "png.txt"));
    assert!(hit("foto?.jpg", "foto7.jpg"));
    assert!(!hit("foto?.jpg", "foto77.jpg"));
    assert!(hit("", "cokolwiek"));
}
#[test]
fn local_time() {
    // Every six hours through a year, across both changes of the clocks.
    for n in 0..1460 {
        let t = std::time::UNIX_EPOCH + Duration::from_secs(1_767_225_600 + n * 21_600);
        assert_eq!(local(t), chrono::DateTime::<chrono::Local>::from(t));
        assert_eq!(
            local(t).to_string(),
            chrono::DateTime::<chrono::Local>::from(t).to_string()
        )
    }
}
#[test]
fn folder_argument() {
    assert_eq!(argument("C:\"".as_ref()), Path::new("C:\\"));
    assert_eq!(
        argument("D:\\Moje pliki".as_ref()),
        Path::new("D:\\Moje pliki")
    );
}
#[test]
fn natural_order() {
    let mut v = ["plik 10", "Łąka", "plik 9", "lama", "zebra"];
    v.sort_by_key(|n| sort_key(n));
    let at = |n: &str| v.iter().position(|v| *v == n).unwrap();
    assert!(at("lama") < at("plik 9") && at("plik 10") < at("zebra"));
    if !wine() {
        assert!(at("plik 9") < at("plik 10"));
    }
}
#[test]
fn text_field() {
    unsafe {
        let mut f = Field::new("Łódź".into());
        f.key(null_mut(), 35, false, false);
        f.key(null_mut(), 37, false, false);
        f.insert("a");
        assert_eq!(f.text, "Łódaź");
        f.key(null_mut(), 8, false, false);
        assert_eq!(f.text, "Łódź");
        f.key(null_mut(), 36, false, false);
        f.key(null_mut(), 39, false, true);
        f.insert("B");
        assert_eq!(f.text, "Bódź");
        let mut f = Field::stem("raport.final.pdf".into());
        f.insert("x");
        assert_eq!(f.text, "x.pdf");
        let mut f = Field::new("ala ma kota".into());
        f.key(null_mut(), 35, false, false);
        f.key(null_mut(), 8, true, false);
        assert_eq!(f.text, "ala ma ");
    }
}
#[test]
fn settings() {
    // Every format this program has written so far still loads.
    assert_eq!(Style::parse("hs"), Style::default());
    assert_eq!(Style::parse("|1|40|60|en").mode, 1);
    let s = Style::parse("|2|79|66|1|pl");
    assert_eq!((s.mode, s.shade, s.shine, s.icons), (2, 79, 66, 1));
    assert_eq!(s.bend, Style::default().bend);
    assert_eq!(Style::parse("|9|400|-1|7|x|y|z"), Style::default());

    let _one = alone();
    let t = Temp::new("cfg");
    unsafe {
        let mut a = app(&t);
        a.pins.clear();
        open(&mut a, &t.0);
        a.act(TogglePin);
        assert_eq!(a.pins, vec![t.0.clone()]);
        a.act(Settings);
        a.act(Language(true));
        assert_eq!(tr("pl", "en"), "en");
        a.act(Material(2));
        a.style.shade = 79;
        a.style.bend = 11;
        a.act(IconMode(2));
        a.save();
        let text = fs::read_to_string(&a.config).unwrap();
        let line = text.lines().next().unwrap();
        assert_eq!(Style::parse(line), a.style);
        assert_eq!(line.split('|').nth(5), Some("en"));
        assert!(text.contains(&t.0.display().to_string()));
        a.act(Language(false));
        a.act(ResetStyle);
        assert_eq!(a.style, Style::default());
        a.act(Unpin(0));
        assert!(a.pins.is_empty());
    }
}
#[test]
fn listing_and_selection() {
    let _one = alone();
    let t = Temp::new("list");
    let folder = t.0.join("Zdjęcia");
    fs::create_dir(&folder).unwrap();
    for n in 0..50 {
        t.file(&format!("Próba {n:02}.txt"), b"abcd");
    }
    let secret = t.0.join("Próba 01.txt");
    unsafe {
        assert_ne!(
            SetFileAttributesW(wide(&secret).as_ptr(), FILE_ATTRIBUTE_HIDDEN),
            0
        );
        assert_eq!(total(&t.0, &|| false), Some(200));
        assert_eq!(total(&t.0, &|| true), None);
        let mut a = app(&t);
        open(&mut a, &t.0);
        assert_eq!(a.indices.len(), 50);
        a.act(Hidden);
        settle(&mut a);
        assert_eq!(a.indices.len(), 51);
        assert!(a.items[a.indices[0]].dir);
        a.query = "PRÓBA 1".into();
        a.filter();
        a.act(All);
        assert_eq!(a.sel.len(), 14);
        a.act(ClearSearch);
        assert_eq!(a.indices.len(), 51);
        a.select(0, false, false);
        a.select(3, false, true);
        a.select(8, true, false);
        assert_eq!(a.sel.len(), 5);
        let kept = a.paths();
        a.refresh();
        settle(&mut a);
        assert_eq!(a.paths(), kept);
        a.act(Invert);
        assert_eq!(a.sel.len(), 46);
        // Sorting keeps folders first and the selection.
        a.act(Sort(2));
        assert_eq!(a.sel.len(), 46);
        assert!(a.items[a.indices[0]].dir);
        // The search below folders finds what the listing does not show.
        t.file("Zdjęcia/głębiej/próba w środku.txt", b"x");
        a.edit(Search, Field::new("środku".into()));
        a.act(Deep);
        settle(&mut a);
        assert_eq!(names(&a), ["próba w środku.txt"]);
        a.act(ClearSearch);
        settle(&mut a);
        assert_eq!(a.indices.len(), 51);
        // Tabs keep their own folder.
        a.add_tab(folder.clone());
        settle(&mut a);
        assert_eq!((a.active, a.tab_path(0)), (1, t.0.as_path()));
        a.cycle(true);
        assert_eq!(a.path, t.0);
        a.close_tab(1);
        assert_eq!(a.tabs.len(), 1);
        a.act(Reopen);
        assert_eq!(a.path, folder);
    }
}
#[test]
fn operations_and_history() {
    let _one = alone();
    let t = Temp::new("ops");
    let one = t.file("jeden.txt", b"1");
    let two = t.file("dwa.txt", b"22");
    let folder = t.0.join("Cel");
    fs::create_dir(&folder).unwrap();
    let run = |op: ops::Op| {
        let made = ops::run(0, &op, &|_| true).unwrap();
        ops::Done { op, made }
    };
    unsafe {
        windows_sys::Win32::System::Ole::OleInitialize(null());
    }
    // Copy next to the original
    let done = run(ops::Op::Transfer {
        paths: vec![one.clone(), two.clone()],
        dir: t.0.clone(),
        cut: false,
    });
    assert_eq!(done.made.len(), 2);
    assert_eq!(fs::read(t.0.join("dwa (2).txt")).unwrap(), b"22");
    ops::undo(0, &done).unwrap();
    assert!(!t.0.join("dwa (2).txt").exists() && two.exists());
    // Move and back
    let done = run(ops::Op::Transfer {
        paths: vec![one.clone(), two.clone()],
        dir: folder.clone(),
        cut: true,
    });
    assert!(!one.exists() && folder.join("jeden.txt").exists());
    ops::undo(0, &done).unwrap();
    assert!(one.exists() && two.exists() && !folder.join("jeden.txt").exists());
    // A folder cannot go into itself
    assert!(ops::run(
        0,
        &ops::Op::Transfer {
            paths: vec![t.0.clone()],
            dir: folder.clone(),
            cut: false,
        },
        &|_| true
    )
    .is_err());
    // Renaming never replaces, and swapping names works
    assert!(rename(&one, &two).is_err());
    let done = run(ops::Op::Rename(vec![
        (one.clone(), two.clone()),
        (two.clone(), one.clone()),
    ]));
    assert_eq!(fs::read(&one).unwrap(), b"22");
    ops::undo(0, &done).unwrap();
    assert_eq!(fs::read(&one).unwrap(), b"1");
    let list = ops::numbered(&[one.clone(), two.clone()], "foto");
    assert_eq!(label(&list[1].1), "foto (2).txt");
    // Recycle
    let done = run(ops::Op::Recycle(vec![two.clone()]));
    assert!(!two.exists() && done.can_undo());
    if !wine() {
        let listed = scan(
            Path::new(BIN),
            true,
            Order {
                by: 0,
                rev: false,
                days: false,
            },
            GENERATION.load(Ordering::Relaxed),
        );
        let names: Vec<_> = listed.unwrap().into_iter().map(|i| i.name).collect();
        assert!(names.contains(&"dwa.txt".to_owned()), "{names:?}");
        ops::undo(0, &done).unwrap();
        assert_eq!(fs::read(&two).unwrap(), b"22");
    }
    // What was not deleted is no part of the history
    assert!(ops::run(0, &ops::Op::Recycle(vec![t.0.join("brak.txt")]), &|_| true).is_err());
    // Shortcut
    let done = run(ops::Op::Shortcut {
        paths: vec![one.clone(), folder.clone()],
        dir: t.0.clone(),
    });
    assert!(done.made.iter().all(|m| m.1.exists()));
    unsafe {
        // Windows may spell the same folder in another way.
        let target = shell::folder_link(&done.made[1].1).unwrap();
        assert_eq!(
            target.canonicalize().unwrap(),
            folder.canonicalize().unwrap()
        );
        assert_eq!(shell::folder_link(&done.made[0].1), None);
    }
    run(ops::Op::Erase(vec![one.clone()]));
    assert!(!one.exists());
}
#[test]
fn recycled_names() {
    let t = Temp::new("bin");
    let note = |file: &str, version: u8, path: &str| {
        let mut data = vec![0u8; 24];
        data[0] = version;
        if version == 2 {
            data.extend((path.encode_utf16().count() as u32 + 1).to_le_bytes())
        }
        data.extend(path.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
        t.file(file, &data);
    };
    let name = |file: &str, shown: &str| ops::real_name(&t.0.join(file), shown);
    note("$IAAAAAA.txt", 2, "C:\\Dokumenty\\żółw.txt.txt");
    assert_eq!(name("$RAAAAAA.txt", "żółw.txt").unwrap(), "żółw.txt.txt");
    note("$IBBBBBB.pdf", 1, "D:\\raport.PDF");
    assert_eq!(name("$RBBBBBB.pdf", "raport").unwrap(), "raport.PDF");
    // Windows translates the names of some folders.
    note("$ICCCCCC", 2, "D:\\Documents");
    assert_eq!(name("$RCCCCCC", "Dokumenty").unwrap(), "Documents");
    // Without a usable note the extension of the data file helps.
    t.file("$IGGGGGG.lnk", b"?");
    assert_eq!(name("$RGGGGGG.lnk", "Gra").unwrap(), "Gra.lnk");
    assert_eq!(name("$RDDDDDD.png", "kot").unwrap(), "kot.png");
    assert_eq!(name("$REEEEEE.png", "kot.PNG"), None);
    assert_eq!(name("$RFFFFFF", "Folder"), None);
}
#[test]
fn archives() {
    let t = Temp::new("zip");
    let long = "zażółć gęślą jaźń\n".repeat(4000);
    t.file("Paczka/głęboko/tekst.txt", long.as_bytes());
    t.file("Paczka/pusty.txt", b"");
    fs::create_dir(t.0.join("Paczka/pusty folder")).unwrap();
    let to = t.0.join("Paczka.zip");
    let zip = ops::Op::Zip {
        paths: vec![t.0.join("Paczka")],
        to: to.clone(),
    };
    ops::run(0, &zip, &|_| true).unwrap();
    assert!(fs::metadata(&to).unwrap().len() < long.len() as u64 / 5);
    // An existing archive stays as it is.
    assert!(ops::run(0, &zip, &|_| true).is_err());
    let out = t.0.join("Wypakowane");
    let unzip = |file: &Path, to: &Path, go: bool| {
        let op = ops::Op::Unzip {
            file: file.to_owned(),
            to: to.to_owned(),
        };
        ops::run(0, &op, &|_| go)
            .map_err(|e| println!("{e}"))
            .is_ok()
    };
    assert!(unzip(&to, &out, true));
    assert_eq!(
        fs::read(out.join("Paczka/głęboko/tekst.txt")).unwrap(),
        long.as_bytes()
    );
    assert!(out.join("Paczka/pusty folder").is_dir());
    // Files of one name from different folders all get in.
    let (a, b) = (t.file("a/Plik.txt", b"a"), t.file("b/plik.txt", b"b"));
    let both = t.0.join("oba.zip");
    let zip = ops::Op::Zip {
        paths: vec![a, b],
        to: both.clone(),
    };
    ops::run(0, &zip, &|_| true).unwrap();
    assert!(unzip(&both, &t.0.join("oba"), true));
    assert_eq!(fs::read(t.0.join("oba/Plik.txt")).unwrap(), b"a");
    assert_eq!(fs::read(t.0.join("oba/plik (2).txt")).unwrap(), b"b");
    // Cancelling leaves nothing behind.
    assert!(!unzip(&to, &t.0.join("Przerwane"), false));
    assert!(!t.0.join("Przerwane").exists());
    // Entries cannot leave the target folder.
    let evil = t.0.join("zly.zip");
    {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(fs::File::create(&evil).unwrap());
        for name in ["../ucieczka.txt", "ok.txt:strumien", "dobry.txt"] {
            z.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"x").unwrap()
        }
        z.finish().unwrap();
    }
    assert!(unzip(&evil, &t.0.join("a/../Zly"), true));
    assert!(!t.0.join("ucieczka.txt").exists());
    let left: Vec<_> = fs::read_dir(t.0.join("Zly")).unwrap().flatten().collect();
    assert_eq!(left.len(), 1);
}
#[test]
fn damage_repaints_exactly() {
    let _one = alone();
    let t = Temp::new("paint");
    for n in 0..80 {
        t.file(
            &format!("Dokument {n:02}.{}", ["txt", "png", "zip"][n % 3]),
            b"abcd",
        );
    }
    unsafe {
        let mut a = app(&t);
        a.find_drives();
        thread::sleep(Duration::from_millis(200));
        open(&mut a, &t.0);
        a.enter.snap(1.);
        let s = Screen::new();
        for view in 0..4 {
            a.act(View(view));
            a.scroll.snap(0.);
            a.dirty = true;
            // Let the width of the pill and the tab marker settle.
            for _ in 0..80 {
                s.frame(&mut a, 1180, 760);
                a.tick(0.05)
            }
            a.dirty = true;
            s.frame(&mut a, 1180, 760);
            for at in [40., 233., 700.] {
                a.scroll.v = a.scroll.to;
                a.scroll.to = at;
                a.tick(0.02);
                s.check(&mut a, &format!("view {view}, scrolling to {at}"))
            }
            a.scroll.snap(a.scroll.to);
            a.dirty = true;
            s.frame(&mut a, 1180, 760);
            for p in [
                (600, 300),
                (600, 420),
                (420, 72),
                (900, 72),
                (1100, 72),
                (60, 150),
                (620, 726),
                (1120, 20),
                (300, 26),
                (1176, 300),
            ] {
                a.hover(p);
                s.check(&mut a, &format!("view {view}, pointer at {p:?}"))
            }
        }
        // Handing the buffer back and growing the window start over.
        a.scroll.snap(0.);
        a.dirty = true;
        let before = s.frame(&mut a, 1180, 760);
        a.canvas = None;
        s.same(&mut a, &before, "a new buffer");
        s.frame(&mut a, 1000, 600);
        s.frame(&mut a, 1180, 760);
        for _ in 0..80 {
            a.tick(0.05)
        }
        s.same(&mut a, &before, "the old size");
    }
}
#[test]
fn every_view_at_every_size() {
    let _one = alone();
    let t = Temp::new("sizes");
    for n in 0..30 {
        t.file(
            &format!("Plik o całkiem długiej nazwie numer {n}.txt"),
            b"abcd",
        );
    }
    unsafe {
        let mut a = app(&t);
        open(&mut a, &t.0);
        a.enter.snap(1.);
        a.select(3, false, false);
        let s = Screen::new();
        for (w, h, dpi) in [
            (820, 520, 1.),
            (1180, 760, 1.25),
            (1400, 920, 1.5),
            (820, 520, 2.),
            (1180, 760, 3.),
        ] {
            a.scale = dpi;
            for view in 0..4 {
                a.view = view;
                a.pane = view == 2;
                let full = ((w as f32 * dpi) as i32, (h as f32 * dpi) as i32);
                a.dirty = true;
                s.frame(&mut a, full.0, full.1);
                let caps: Vec<Box4> = [Min, Max, Close]
                    .iter()
                    .map(|k| a.hits.iter().find(|(_, a)| a == k).unwrap().0)
                    .collect();
                assert!(caps.windows(2).all(|p| p[0][0] + p[0][2] <= p[1][0]));
                assert!(caps[2][0] + caps[2][2] <= w);
                for sheet in [Settings, Rename, Peek, Delete] {
                    a.show(sheet);
                    a.dirty = true;
                    s.frame(&mut a, full.0, full.1);
                    for (b, act) in &a.hits {
                        if !matches!(act, Cancel | Empty) {
                            assert!(
                                b[0] >= 0 && b[1] >= 0 && b[0] + b[2] <= w && b[1] + b[3] <= h,
                                "{w}x{h}: control outside the window"
                            )
                        }
                    }
                    a.act(Cancel)
                }
                a.popup(menu::Kind::Context, (w - 5, h - 5));
                s.frame(&mut a, full.0, full.1);
                assert!(a.hits.iter().all(|(b, _)| b[1] + b[3] <= h + 1));
                a.act(Cancel)
            }
        }
    }
}
#[test]
fn watcher_reports_changes() {
    let t = Temp::new("watch");
    let (tx, rx) = channel();
    let w = Watcher::new(t.0.clone(), Wake(tx, 0));
    let seen = (0..25).any(|i| {
        thread::sleep(Duration::from_millis(60));
        t.file(&format!("nowy-{i}.txt"), b"");
        matches!(
            rx.recv_timeout(Duration::from_millis(80)),
            Ok(Event::Changed(_))
        )
    });
    assert!(seen);
    // Ending it must not block, or closing a folder would.
    let start = Instant::now();
    drop(w);
    assert!(start.elapsed() < Duration::from_millis(500));
}
#[test]
fn shell_drag() {
    unsafe {
        assert!(windows_sys::Win32::System::Ole::OleInitialize(null()) >= 0);
        let t = Temp::new("ole");
        let target = t.0.join("dest");
        fs::create_dir(&target).unwrap();
        let p = t.file("test.txt", b"drag");
        preview::check(&p);
        if !wine() {
            drag::probe(&target, &p).unwrap();
        }
        windows_sys::Win32::System::Ole::OleUninitialize();
    }
}
#[test]
fn artwork() {
    for side in [16, 23, 52, 144] {
        let all: Vec<Vec<u32>> = (0..19).map(|n| art::draw(n, side)).collect();
        for (n, a) in all.iter().enumerate() {
            assert_eq!(a.len() as i32, side * side);
            assert!(a.iter().any(|p| p >> 24 == 255) && a.iter().any(|p| p >> 24 == 0));
            assert!(all[..n].iter().all(|b| a != b), "{n} repeats")
        }
    }
    assert_eq!(art::kind("pdf", false, false), 8);
    assert_eq!(art::kind("xlsx", false, false), 10);
    assert_eq!(art::kind("xyz", false, false), 18);
}
/// Pictures for looking at: `SZKLO_FRAMES=<folder> cargo test frames`.
#[test]
fn frames() {
    let Some(out) = std::env::var_os("SZKLO_FRAMES").filter(|v| !v.is_empty()) else {
        return;
    };
    let _one = alone();
    let t = Temp::new("frames");
    unsafe {
        let mut a = app(&t);
        a.pins = vec![
            known(&FOLDERID_Desktop, "Desktop"),
            known(&FOLDERID_Downloads, "Downloads"),
            known(&FOLDERID_Documents, "Documents"),
            known(&FOLDERID_Pictures, "Pictures"),
            known(&FOLDERID_Music, "Music"),
        ];
        let from = std::env::var_os("SZKLO_FOLDER").map_or(t.0.clone(), PathBuf::from);
        open(&mut a, &from);
        let s = Screen::new();
        let dpi = 1.5;
        a.scale = dpi;
        let (w, h) = ((1180. * dpi) as i32, (760. * dpi) as i32);
        let save = |a: &mut App, name: &str| {
            for _ in 0..30 {
                a.poll();
                a.tick(0.2);
                a.dirty = true;
                s.frame(a, w, h);
                thread::sleep(Duration::from_millis(10))
            }
            let data = s.frame(a, w, h);
            fs::write(
                PathBuf::from(&out).join(format!("{name}.{w}x{h}.bgra")),
                data,
            )
            .unwrap()
        };
        a.select(1, false, false);
        save(&mut a, "list");
        a.popup(menu::Kind::Context, (560, 250));
        save(&mut a, "menu");
        a.act(Cancel);
        a.act(View(3));
        a.pane = true;
        a.act(All);
        a.select(a.indices[a.indices.len() - 3], false, false);
        a.scroll.snap(330.);
        save(&mut a, "photos");
        a.pane = false;
        a.act(Settings);
        save(&mut a, "settings");
        a.act(Cancel);
        a.act(Peek);
        save(&mut a, "peek");
    }
}
/// What a frame costs: `cargo test --release speed -- --ignored --nocapture`.
#[test]
#[ignore]
fn speed() {
    let _one = alone();
    let t = Temp::new("speed");
    for n in 0..2000 {
        t.file(
            &format!("Dokument {n:04}.{}", ["txt", "png", "zip"][n % 3]),
            b"",
        );
    }
    unsafe {
        let start = Instant::now();
        let mut a = app(&t);
        println!("listing: state {:?}", start.elapsed());
        let s = Screen::new();
        for view in [0, 1, 3] {
            let start = Instant::now();
            open(&mut a, &t.0);
            a.act(View(view));
            a.scale = 1.5;
            a.canvas = None;
            a.dirty = true;
            a.paint(s.0, false, 1770, 1140);
            println!("listing: first frame of view {view} {:?}", start.elapsed());
        }
        a.act(View(0));
        let start = Instant::now();
        open(&mut a, &t.0);
        println!("listing 2000 files  {:?}", start.elapsed());
        let start = Instant::now();
        let n = fs::read_dir(&t.0)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().metadata().is_ok())
            .count();
        println!("listing raw {n}  {:?}", start.elapsed());
        let start = Instant::now();
        rank(&mut a.items);
        println!("listing rank  {:?}", start.elapsed());
        a.enter.snap(1.);
        let s = Screen::new();
        for (dpi, w, h) in [(1., 1180, 760), (1.5, 1920, 1080), (1.5, 2560, 1440)] {
            a.scale = dpi;
            a.act(Cancel);
            a.act(View(0));
            a.dirty = true;
            a.paint(s.0, false, w, h);
            let mut time = |name: &str, f: &mut dyn FnMut(&mut App, usize)| {
                let start = Instant::now();
                for n in 0..40 {
                    f(&mut a, n);
                    a.paint(s.0, false, w, h)
                }
                let ms = start.elapsed().as_secs_f64() * 25.;
                println!("{w}x{h} {name:<18} {ms:6.2} ms")
            };
            time("whole window", &mut |a, _| a.dirty = true);
            time("scrolling", &mut |a, n| {
                a.scroll.snap(n as f32 * 7.);
                let (w, h) = a.size;
                a.touch(a.content(w, h))
            });
            time("pointer over rows", &mut |a, n| {
                a.hover((500, 200 + n as i32 * 9));
            });
            a.act(Settings);
            a.paint(s.0, false, w, h);
            let mut time = |name: &str, f: &mut dyn FnMut(&mut App, usize)| {
                let start = Instant::now();
                for n in 0..40 {
                    f(&mut a, n);
                    a.paint(s.0, false, w, h)
                }
                let ms = start.elapsed().as_secs_f64() * 25.;
                println!("{w}x{h} {name:<18} {ms:6.2} ms")
            };
            time("sheet opening", &mut |a, n| {
                a.pop.v = n as f32 / 40.;
                a.dirty = true
            });
        }
    }
}

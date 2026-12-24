use super::*;
#[test]
fn names() {
    for name in ["..", ".", "a/b", "x.", "a:b", ""] {
        assert!(!valid(name))
    }
    assert!(valid("Łódź 2026.txt"))
}
#[test]
fn files_and_render() {
    unsafe {
        let root = std::env::temp_dir().join(format!(
            "szklo-{}-{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let folder = root.join("Zdjęcia");
        fs::create_dir(&folder).unwrap();
        for n in 0..50 {
            fs::write(root.join(format!("Próba {n:02}.txt")), b"abcd").unwrap()
        }
        let src = root.join("Próba 01.txt");
        let dest = folder.join("Próba 01.txt");
        clip::paste(vec![src.clone()], folder.clone(), false).unwrap();
        assert!(rename(&src, &dest).is_err());
        assert_eq!(fs::read(&src).unwrap(), b"abcd");
        assert!(clip::paste(vec![root.clone()], folder.clone(), false).is_err());
        assert_ne!(
            SetFileAttributesW(wide(&src).as_ptr(), FILE_ATTRIBUTE_HIDDEN),
            0
        );
        let g = GENERATION.load(Ordering::Relaxed);
        assert_eq!(total(&root, g), Some(204));
        assert_eq!(scan(&root, false, false, 0, false, g).unwrap().len(), 50);
        assert_eq!(scan(&root, true, false, 0, false, g).unwrap().len(), 51);
        let mut a = App::new(null_mut(), true);
        a.path = root.clone();
        a.hidden = true;
        a.load();
        for _ in 0..200 {
            a.poll();
            if !a.loading {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10))
        }
        assert_eq!(a.rows.len(), 51);
        a.config = root.join("cfg").join("settings.txt");
        a.pins.clear();
        a.act(TogglePin);
        assert_eq!(a.pins, vec![root.clone()]);
        assert!(fs::read_to_string(&a.config)
            .unwrap()
            .contains(&root.display().to_string()));
        a.act(Unpin(0));
        assert!(a.pins.is_empty());
        a.act(Settings);
        a.act(Language(true));
        assert_eq!(tr("pl", "en"), "en");
        assert!(fs::read_to_string(&a.config)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .ends_with("|en"));
        a.act(Language(false));
        a.act(Material(2));
        a.style.shade = 79;
        a.style.shine = 66;
        a.save();
        assert_eq!(
            Style::parse(
                fs::read_to_string(&a.config)
                    .unwrap()
                    .lines()
                    .next()
                    .unwrap()
            ),
            a.style
        );
        assert_eq!(Style::parse("hs"), Style::default());
        a.act(IconMode(1));
        assert!(a.icons.is_some());
        assert_eq!(
            Style::parse(
                fs::read_to_string(&a.config)
                    .unwrap()
                    .lines()
                    .next()
                    .unwrap()
            )
            .icons,
            1
        );
        a.act(IconMode(2));
        assert!(a.icons.is_none());
        assert_eq!(a.style.icons, 2);
        a.act(ResetStyle);
        assert!(a.icons.is_none());
        assert_eq!(a.style.icons, 0);
        assert_eq!(Style::parse("hs|1|32|52|en").icons, 0);
        a.act(Confirm);
        a.query = "PRÓBA 1".into();
        a.filter();
        a.act(All);
        assert_eq!(a.sel.len(), 10);
        assert!(a.paths().iter().all(|p| label(p).contains("Próba 1")));
        a.act(ClearSearch);
        assert_eq!(a.rows.len(), 51);
        fs::remove_file(&a.config).unwrap();
        fs::remove_dir(root.join("cfg")).unwrap();
        assert!(a.items[0].dir);
        a.select(0, false, false);
        a.select(3, false, true);
        a.select(8, true, false);
        assert_eq!(a.sel.len(), 5);
        let mut c = Canvas::new(null_mut(), 1140, 740, 1., (400, 310)).unwrap();
        for n in [0, 3, 6, 4, 36, 0] {
            a.scroll = n;
            c.begin(n != 0, (400, 310));
            a.render(&mut c, 1140, 740);
            c.update(true, n != 0);
            let mut check = Canvas::new(null_mut(), 1140, 740, 1., (400, 310)).unwrap();
            check.begin(false, (400, 310));
            a.render(&mut check, 1140, 740);
            check.update(true, false);
            assert!(c.pixels() == check.pixels(), "scroll {n}");
        }
        assert!(a.icons.is_none());
        a.drop_on = Some(Row(0));
        c.begin(false, (400, 310));
        a.render(&mut c, 1140, 740);
        c.update(true, false);
        if let Some(p) = std::env::var_os("SZKLO_TEST_FRAME") {
            fs::write(p, c.pixels()).unwrap()
        }
        a.drop_on = None;
        for (width, height, dpi) in [
            (810, 510, 1.0),
            (1140, 740, 1.25),
            (1280, 920, 1.5),
            (810, 510, 2.0),
        ] {
            let mut canvas = Canvas::new(
                null_mut(),
                (width as f32 * dpi) as i32,
                (height as f32 * dpi) as i32,
                dpi,
                (0, 0),
            )
            .unwrap();
            canvas.begin(false, (0, 0));
            a.render(&mut canvas, width, height);
            canvas.update(true, false);
            let caps: Vec<_> = canvas
                .hits
                .iter()
                .filter(|(_, key)| matches!(key, Min | Max | Close))
                .collect();
            assert_eq!(caps.len(), 3);
            assert!(caps.windows(2).all(|p| p[0].0[0] + p[0].0[2] <= p[1].0[0]));
            a.scroll = 2;
            canvas.begin(true, (0, 0));
            a.render(&mut canvas, width, height);
            canvas.update(true, true);
        }
        a.select(0, false, false);
        a.act(OpenWith);
        assert!(a.chooser.is_none());
        a.select(1, false, false);
        a.menu = Some((220, 330));
        c.begin(false, (0, 0));
        a.render(&mut c, 1140, 740);
        assert!(c.hits.iter().any(|(_, act)| *act == OpenWith));
        a.act(OpenWith);
        for _ in 0..500 {
            a.poll();
            c.begin(false, (0, 0));
            a.render(&mut c, 1140, 740);
            if c.hits.iter().any(|(_, act)| *act == UseApp(0)) {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10))
        }
        assert!(c.hits.iter().any(|(_, act)| *act == UseApp(0)));
        assert!(c.hits.iter().any(|(_, act)| *act == BrowseApp));
        c.update(true, false);
        if let Some(p) = std::env::var_os("SZKLO_OPEN_FRAME") {
            fs::write(p, c.pixels()).unwrap()
        }
        a.key(27);
        assert!(a.chooser.is_none() && a.dialog.is_none());
        a.select(0, false, false);
        a.select(3, false, true);
        a.select(8, true, false);
        a.act(OpenWith);
        assert!(a.chooser.is_none());
        a.scroll = 2;
        a.refresh();
        for _ in 0..200 {
            a.poll();
            if !a.loading {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10))
        }
        assert_eq!(a.sel.len(), 5);
        assert_eq!(a.scroll, 2);
        a.add_tab(folder.clone());
        assert_eq!(a.active, 1);
        assert_eq!(a.tab_path(0), root.as_path());
        a.cycle(true);
        assert_eq!(a.path, root);
        assert_eq!(a.tab_path(1), folder.as_path());
        c.begin(false, (0, 0));
        a.render(&mut c, 1140, 740);
        a.hits = c.hits.clone();
        let tab = a.destination((368, 22)).unwrap();
        assert_eq!(tab.1, folder);
        assert!(a.destination((36, 22)).is_none());
        a.close_tab(1);
        assert_eq!(a.tabs.len(), 1);
        a.edit(Address, "Łódź".into());
        a.key(35);
        a.key(37);
        a.insert("a");
        assert_eq!(a.input, "Łódaź");
        a.key(8);
        assert_eq!(a.input, "Łódź");
        a.act(Cancel);
        let (tx, rx) = channel();
        let p = root.clone();
        let g = GENERATION.load(Ordering::Relaxed);
        let watcher = thread::spawn(move || watch(&p, g, Wake(tx, 0)));
        let mut received = false;
        for i in 0..15 {
            thread::sleep(std::time::Duration::from_millis(80));
            fs::write(root.join(format!("watch-{i}.txt")), b"").unwrap();
            if matches!(
                rx.recv_timeout(std::time::Duration::from_millis(80)),
                Ok(Event::Changed(_))
            ) {
                received = true;
                break;
            }
        }
        assert!(received);
        a.downloads = root.clone();
        a.load();
        for _ in 0..200 {
            a.poll();
            if !a.loading {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10))
        }
        assert!(a.rows[0].1);
        assert_eq!(group(&a.items[0]), tr("Dzisiaj", "Today"));
        watcher.join().unwrap();
        fs::remove_dir_all(root).unwrap()
    }
}

#[test]
fn shell_drag() {
    unsafe {
        assert!(windows_sys::Win32::System::Ole::OleInitialize(null()) >= 0);
        let dir = std::env::temp_dir().join(format!(
            "szklo-ole-{}-{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap()
        ));
        let target = dir.join("dest");
        fs::create_dir_all(&target).unwrap();
        let p = dir.join("test.txt");
        fs::write(&p, "drag").unwrap();
        preview::check(&p);
        drag::probe(&target, &p).unwrap();
        windows_sys::Win32::System::Ole::OleUninitialize();
        fs::remove_dir_all(dir).unwrap()
    }
}

#[test]
fn embedded_icons() {
    unsafe {
        let mut c = Canvas::new(null_mut(), 19 * 48, 56, 1., (-1, -1)).unwrap();
        c.begin(false, (-1, -1));
        for id in 0..19 {
            assert!(c.embedded(id, 4 + 48 * id as i32, 8, 40));
        }
        c.update(false, false);
        if let Some(p) = std::env::var_os("SZKLO_ATLAS") {
            fs::write(p, c.pixels()).unwrap()
        }
        let mut unique = BTreeSet::new();
        for id in 0..19 {
            let mut buf = vec![];
            for row in c.pixels().as_chunks::<{ 19 * 48 * 4 }>().0 {
                buf.extend_from_slice(&row[id * 192..(id + 1) * 192]);
            }
            assert!(unique.insert(buf));
        }
        assert_eq!(builtin::kind("pdf", false, false), 8);
        assert_eq!(builtin::kind("xlsx", false, false), 10);
        assert_eq!(builtin::kind("xyz", false, false), 18);
    }
}

//! File operations and their history. Windows does the copying, moving and recycling,
//! so conflicts, progress and administrator prompts look the way people know them.
use super::*;
use std::{
    collections::HashSet,
    io::{Read, Write},
};
use trash::TrashItem;

#[derive(Clone)]
pub enum Op {
    Transfer {
        paths: Vec<PathBuf>,
        dir: PathBuf,
        cut: bool,
    },
    Recycle(Vec<PathBuf>),
    Erase(Vec<PathBuf>),
    Create {
        path: PathBuf,
        dir: bool,
    },
    Rename(Vec<(PathBuf, PathBuf)>),
    Zip {
        paths: Vec<PathBuf>,
        to: PathBuf,
    },
    Unzip {
        file: PathBuf,
        to: PathBuf,
    },
    Shortcut {
        paths: Vec<PathBuf>,
        dir: PathBuf,
    },
    Restore(Vec<TrashItem>),
    Purge(Vec<TrashItem>),
}
/// What an operation left behind: pairs of old and new paths.
#[derive(Clone)]
pub struct Done {
    pub op: Op,
    pub made: Vec<(PathBuf, PathBuf)>,
}
impl Done {
    pub fn can_undo(&self) -> bool {
        match self.op {
            Op::Erase(_) | Op::Purge(_) | Op::Restore(_) => false,
            _ => !self.made.is_empty(),
        }
    }
    pub fn name(&self) -> &'static str {
        match self.op {
            Op::Transfer { cut: false, .. } => tr("kopiowanie", "copy"),
            Op::Transfer { .. } => tr("przeniesienie", "move"),
            Op::Recycle(_) => tr("usunięcie", "delete"),
            Op::Create { .. } => tr("utworzenie", "create"),
            Op::Rename(_) => tr("zmianę nazwy", "rename"),
            Op::Zip { .. } => tr("spakowanie", "compress"),
            Op::Unzip { .. } => tr("wypakowanie", "extract"),
            Op::Shortcut { .. } => tr("utworzenie skrótu", "shortcut"),
            _ => "",
        }
    }
}
/// Called with the progress in percent. Returns false once the user cancelled.
pub type Report<'a> = &'a dyn Fn(u32) -> bool;
type Fail = Box<dyn std::error::Error>;
type Made = Vec<(PathBuf, PathBuf)>;

#[repr(C)]
struct Mapping {
    old: *const u16,
    new: *const u16,
    old_len: i32,
    new_len: i32,
}
#[repr(C)]
struct Mappings {
    count: u32,
    list: *const Mapping,
}
fn joined<'a>(paths: impl Iterator<Item = &'a Path>) -> Vec<u16> {
    let mut v: Vec<u16> = paths.flat_map(wide).collect();
    v.push(0);
    v
}
/// Run one Shell operation. Returns the files that Windows gave another name.
unsafe fn shell(
    hwnd: usize,
    func: u32,
    from: &[PathBuf],
    to: &[PathBuf],
    flags: u32,
) -> Result<Made, Fail> {
    let from = joined(from.iter().map(|p| p.as_path()));
    let to = joined(to.iter().map(|p| p.as_path()));
    let mut op: SHFILEOPSTRUCTW = zeroed();
    op.hwnd = hwnd as HWND;
    op.wFunc = func;
    op.pFrom = from.as_ptr();
    op.pTo = to.as_ptr();
    let mut flags = flags | FOF_WANTMAPPINGHANDLE | FOF_NOCONFIRMMKDIR;
    if hwnd == 0 {
        flags |= FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI
    }
    op.fFlags = flags as u16;
    let code = SHFileOperationW(&mut op);
    let mut renamed = vec![];
    if !op.hNameMappings.is_null() {
        let map = &*(op.hNameMappings as *const Mappings);
        for n in 0..map.count as usize {
            let m = &*map.list.add(n);
            let text = |p: *const u16, n: i32| {
                PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
                    p, n as usize,
                )))
            };
            renamed.push((text(m.old, m.old_len), text(m.new, m.new_len)))
        }
        SHFreeNameMappings(op.hNameMappings as _);
    }
    if code != 0 && code != ERROR_CANCELLED as i32 && op.fAnyOperationsAborted == 0 {
        return Err(match code {
            0x71 | 0x72 => tr(
                "Plik źródłowy i docelowy to ten sam plik",
                "The source and destination are the same file",
            )
            .into(),
            0x78 | 5 => tr("Odmowa dostępu", "Access denied").into(),
            0x79 | 0x7c | 206 => tr(
                "Ścieżka jest za długa lub błędna",
                "The path is too long or invalid",
            )
            .into(),
            _ => format!(
                "{} (0x{code:X})",
                tr("Operacja nie powiodła się", "The operation failed")
            )
            .into(),
        });
    }
    Ok(renamed)
}
fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}
fn transfer(hwnd: usize, paths: &[PathBuf], dir: &Path, cut: bool) -> Result<Made, Fail> {
    let within = |p: &PathBuf| p.parent().is_some_and(|p| same_folder(p, dir));
    let paths: Vec<PathBuf> = paths
        .iter()
        .filter(|p| p.file_name().is_some() && !(cut && within(p)))
        .cloned()
        .collect();
    if paths.is_empty() {
        return Ok(vec![]);
    }
    let real = dir.canonicalize()?;
    for p in &paths {
        let p = p.canonicalize()?;
        if real != p && !real.starts_with(&p) {
            continue;
        }
        return Err(tr(
            "Folder docelowy jest wewnątrz źródła",
            "The destination is inside the source folder",
        )
        .into());
    }
    let func = if cut { FO_MOVE } else { FO_COPY };
    // Copies placed next to their originals get a new name.
    let beside = !cut && paths.iter().all(within);
    let to: Vec<PathBuf> = paths
        .iter()
        .map(|p| match beside {
            true => free_name(dir, &label(p)),
            false => dir.join(p.file_name().unwrap()),
        })
        .collect();
    let unique = to.iter().collect::<HashSet<_>>().len() == to.len();
    if unique && !to.iter().any(|p| exists(p)) {
        // Exact targets leave an exact history to undo.
        unsafe { shell(hwnd, func, &paths, &to, FOF_MULTIDESTFILES)? };
        return Ok(paths
            .into_iter()
            .zip(to)
            .filter(|(from, to)| exists(to) && !(cut && exists(from)))
            .collect());
    }
    // Windows asks what to do about names that are taken.
    let plan: Vec<(PathBuf, PathBuf, bool)> = paths
        .iter()
        .map(|p| {
            let to = dir.join(p.file_name().unwrap());
            let taken = exists(&to);
            (p.clone(), to, taken)
        })
        .collect();
    let renamed = unsafe { shell(hwnd, func, &paths, &[dir.to_owned()], 0)? };
    Ok(plan
        .into_iter()
        .filter_map(|(from, to, taken)| {
            let new = renamed.iter().find(|(old, _)| *old == to || *old == from);
            if let Some((_, new)) = new {
                let new = if new.is_absolute() {
                    new.clone()
                } else {
                    dir.join(new)
                };
                return Some((from, new));
            }
            // Something that was already there is not ours to undo.
            let gone = !cut || !exists(&from);
            (!taken && exists(&to) && gone).then_some((from, to))
        })
        .collect())
}
fn rename_all(list: &[(PathBuf, PathBuf)]) -> Result<Made, Fail> {
    let clash = list
        .iter()
        .any(|(from, to)| list.iter().any(|(other, _)| other == to && other != from));
    let mut steps: Made = vec![];
    if clash {
        // Swap through temporary names when old and new names overlap.
        let hop =
            |n: usize, p: &Path| p.with_file_name(format!("~szklo-{}-{n}", std::process::id()));
        for (n, (from, _)) in list.iter().enumerate() {
            steps.push((from.clone(), hop(n, from)))
        }
        for (n, (from, to)) in list.iter().enumerate() {
            steps.push((hop(n, from), to.clone()))
        }
    } else {
        steps = list.iter().filter(|(a, b)| a != b).cloned().collect()
    }
    for (n, (from, to)) in steps.iter().enumerate() {
        if let Err(e) = rename(from, to) {
            for (from, to) in steps[..n].iter().rev() {
                let _ = rename(to, from);
            }
            return Err(e.into());
        }
    }
    Ok(list.to_vec())
}
/// Names for a batch rename: `photo (1).jpg`, `photo (2).jpg`…
pub fn numbered(paths: &[PathBuf], name: &str) -> Vec<(PathBuf, PathBuf)> {
    let width = paths.len().to_string().len();
    paths
        .iter()
        .enumerate()
        .map(|(n, p)| {
            let ext = match p.extension() {
                Some(e) if !p.is_dir() => format!(".{}", e.to_string_lossy()),
                _ => String::new(),
            };
            let to = p.with_file_name(format!("{name} ({:0width$}){ext}", n + 1));
            (p.clone(), to)
        })
        .collect()
}
fn stopped() -> Fail {
    tr("Anulowano", "Cancelled").into()
}
fn pour(
    from: &mut dyn Read,
    to: &mut dyn Write,
    done: &mut u64,
    all: u64,
    report: Report,
) -> Result<(), Fail> {
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n])?;
        *done += n as u64;
        if !report((*done * 100 / all.max(1)).min(100) as u32) {
            return Err(stopped());
        }
    }
}
fn compress(paths: &[PathBuf], to: fs::File, report: Report) -> Result<(), Fail> {
    use chrono::{Datelike, Timelike};
    use zip::{write::SimpleFileOptions, CompressionMethod};
    let mut files = vec![];
    let mut all = 0;
    let mut stack: Vec<(PathBuf, String)> = vec![];
    let mut taken = HashSet::new();
    for p in paths {
        // Search results from different folders may share a name.
        let mut name = label(p);
        for n in 2.. {
            if taken.insert(name.to_lowercase()) {
                break;
            }
            name = numbered_name(&label(p), n)
        }
        stack.push((p.clone(), name))
    }
    stack.reverse();
    while let Some((path, name)) = stack.pop() {
        if !report(0) {
            return Err(stopped());
        }
        let m = fs::symlink_metadata(&path)?;
        // Links and junctions stay out. Cloud folders are real folders.
        if m.is_symlink() {
            continue;
        }
        if m.is_dir() {
            for e in fs::read_dir(&path)? {
                let e = e?;
                stack.push((
                    e.path(),
                    format!("{name}/{}", e.file_name().to_string_lossy()),
                ))
            }
        }
        all += m.len();
        files.push((path, name, m))
    }
    let mut out = zip::ZipWriter::new(std::io::BufWriter::new(to));
    let mut done = 0;
    for (path, name, m) in files {
        let packed = matches!(
            art::kind(&extension(&path), false, false),
            2..=5 | 8..=11
        ) && !matches!(
            extension(&path).as_str(),
            "bmp" | "wav" | "svg" | "csv" | "tar" | "doc" | "xls"
        );
        let mut o = SimpleFileOptions::default()
            .compression_method(if packed {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            })
            .large_file(m.len() >= u32::MAX as u64);
        if let Ok(t) = m.modified() {
            let t = chrono::DateTime::<chrono::Local>::from(t);
            if let Ok(t) = zip::DateTime::from_date_and_time(
                t.year().clamp(1980, 2107) as u16,
                t.month() as u8,
                t.day() as u8,
                t.hour() as u8,
                t.minute() as u8,
                t.second().min(59) as u8,
            ) {
                o = o.last_modified_time(t)
            }
        }
        if m.is_dir() {
            out.add_directory(name, o)?
        } else {
            out.start_file(name, o)?;
            pour(
                &mut fs::File::open(&path)?,
                &mut out,
                &mut done,
                all,
                report,
            )?
        }
    }
    out.finish()?.flush()?;
    Ok(())
}
fn extract(file: &Path, to: &Path, report: Report) -> Result<(), Fail> {
    if extension(file) != "zip" {
        return extract_tar(file, to, report);
    }
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(fs::File::open(file)?))?;
    let mut all = 0;
    for n in 0..zip.len() {
        all += zip.by_index_raw(n)?.size()
    }
    let mut done = 0;
    for n in 0..zip.len() {
        let mut e = zip.by_index(n)?;
        // Entries that point outside the target folder are dropped.
        let Some(name) = e.enclosed_name() else {
            continue;
        };
        if e.is_symlink()
            || name
                .components()
                .any(|c| c.as_os_str().to_string_lossy().contains(':'))
        {
            continue;
        }
        let path = to.join(name);
        if e.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?
        }
        let mut out = fs::File::create(&path)?;
        pour(&mut e, &mut out, &mut done, all, report)?;
        let time = e.last_modified().and_then(|t| {
            chrono::NaiveDate::from_ymd_opt(t.year() as i32, t.month() as u32, t.day() as u32)?
                .and_hms_opt(t.hour() as u32, t.minute() as u32, t.second() as u32)?
                .and_local_timezone(chrono::Local)
                .earliest()
        });
        if let Some(t) = time {
            let _ = out.set_modified(t.into());
        }
    }
    Ok(())
}
/// Windows ships bsdtar, which also reads 7z, rar, tar and gz.
fn extract_tar(file: &Path, to: &Path, report: Report) -> Result<(), Fail> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into());
    let mut child = std::process::Command::new(PathBuf::from(root).join("System32/tar.exe"))
        .arg("-xf")
        .arg(file)
        .arg("-C")
        .arg(to)
        .stdin(std::process::Stdio::null())
        .creation_flags(0x08000000)
        .spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            return Err(tr(
                "Nie można wypakować tego archiwum",
                "This archive cannot be extracted",
            )
            .into());
        }
        if !report(0) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(stopped());
        }
        thread::sleep(std::time::Duration::from_millis(80))
    }
}
pub fn archive(ext: &str) -> bool {
    matches!(
        ext,
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst" | "cab" | "iso"
    )
}
pub fn bin_error(e: &trash::Error) -> String {
    match e {
        trash::Error::RestoreCollision { path, .. } => format!(
            "{} {}",
            tr(
                "W starym miejscu jest już:",
                "The old location already has:"
            ),
            label(path)
        ),
        _ => tr(
            "Kosz odmówił wykonania operacji",
            "The Recycle Bin refused the operation",
        )
        .into(),
    }
}
/// Everything in the Recycle Bin under its real name. The Shell lists the names it displays,
/// which lack the extension unless the user turned that on.
pub fn bin() -> Result<Vec<trash::TrashItem>, trash::Error> {
    let mut list = trash::os_limited::list()?;
    for t in &mut list {
        if let Some(name) = real_name(Path::new(&t.id), &t.name.to_string_lossy()) {
            t.name = name.into()
        }
    }
    Ok(list)
}
/// `$Rxxxxxx.txt` holds the data, `$Ixxxxxx.txt` next to it the old path.
pub fn real_name(data: &Path, shown: &str) -> Option<String> {
    let rest = data.file_name()?.to_str()?.strip_prefix("$R")?;
    let noted = fs::read(data.with_file_name(format!("$I{rest}")))
        .ok()
        .and_then(|note| {
            // Windows 10 added the length of the path to the header.
            let start = match note.first()? {
                1 => 24,
                2 => 28,
                _ => return None,
            };
            let text: Vec<u16> = note
                .get(start..)?
                .as_chunks()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|c| *c != 0)
                .collect();
            let text = String::from_utf16(&text).ok()?;
            let name = text.rsplit('\\').next()?;
            (!name.is_empty()).then(|| name.to_owned())
        });
    noted.or_else(|| {
        let ext = format!(".{}", Path::new(rest).extension()?.to_str()?);
        let whole = shown.to_lowercase().ends_with(&ext.to_lowercase());
        (!whole).then(|| format!("{shown}{ext}"))
    })
}
/// Whether two spellings lead to the same folder: short names, links, upper and lower case.
fn same_folder(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().to_lowercase();
    plain(a) == plain(b) || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}
/// Bring back the newest recycled copy of every path.
fn restore(paths: &[PathBuf]) -> Result<(), Fail> {
    let mut list = bin().map_err(|e| bin_error(&e))?;
    list.sort_by_key(|t| std::cmp::Reverse(t.time_deleted));
    let mut back = vec![];
    for p in paths {
        let (Some(dir), name) = (p.parent(), label(p).to_lowercase()) else {
            continue;
        };
        if let Some(n) = list.iter().position(|t| {
            t.name.to_string_lossy().to_lowercase() == name && same_folder(&t.original_parent, dir)
        }) {
            back.push(list.remove(n))
        }
    }
    if back.is_empty() {
        return Err(tr(
            "Nie ma już tego w Koszu",
            "It is no longer in the Recycle Bin",
        )
        .into());
    }
    trash::os_limited::restore_all(back).map_err(|e| bin_error(&e))?;
    Ok(())
}
unsafe fn recycle(hwnd: usize, paths: &[PathBuf]) -> Result<Made, Fail> {
    // Szkło asked already. Windows still warns before anything is lost for good.
    let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING;
    let before: Vec<_> = paths.iter().filter(|p| exists(p)).cloned().collect();
    if before.is_empty() {
        return Err(tr("Tych plików już nie ma", "These files no longer exist").into());
    }
    shell(hwnd, FO_DELETE, &before, &[], flags)?;
    // Whoever says no to that warning keeps the file, which must not enter the history.
    let gone: Made = before
        .into_iter()
        .filter(|p| !exists(p))
        .map(|p| (p.clone(), p))
        .collect();
    if gone.is_empty() {
        return Err(stopped());
    }
    Ok(gone)
}
pub fn run(hwnd: usize, op: &Op, report: Report) -> Result<Made, Fail> {
    unsafe {
        match op {
            Op::Transfer { paths, dir, cut } => transfer(hwnd, paths, dir, *cut),
            Op::Recycle(paths) => recycle(hwnd, paths),
            Op::Erase(paths) => shell(hwnd, FO_DELETE, paths, &[], FOF_NOCONFIRMATION),
            Op::Create { path, dir } => {
                if *dir {
                    fs::create_dir(path)?
                } else {
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(path)?;
                }
                Ok(vec![(path.clone(), path.clone())])
            }
            Op::Rename(list) => rename_all(list),
            Op::Zip { paths, to } => {
                // Fails for an existing file, which then stays as it is.
                let file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(to)?;
                if let Err(e) = compress(paths, file, report) {
                    let _ = fs::remove_file(to);
                    return Err(e);
                }
                Ok(vec![(to.clone(), to.clone())])
            }
            Op::Unzip { file, to } => {
                fs::create_dir(to)?;
                if let Err(e) = extract(file, to, report) {
                    // The folder is new, so everything in it is a part of the failed extraction.
                    let _ = fs::remove_dir_all(to);
                    return Err(e);
                }
                Ok(vec![(to.clone(), to.clone())])
            }
            Op::Shortcut { paths, dir } => {
                let mut made = vec![];
                for p in paths {
                    let name = format!("{} — {}.lnk", label(p), tr("skrót", "shortcut"));
                    let to = free_name(dir, &name);
                    shell::shortcut(p, &to)?;
                    made.push((p.clone(), to))
                }
                Ok(made)
            }
            Op::Restore(list) => {
                trash::os_limited::restore_all(list.clone()).map_err(|e| bin_error(&e))?;
                Ok(vec![])
            }
            Op::Purge(list) => {
                trash::os_limited::purge_all(list.clone()).map_err(|e| bin_error(&e))?;
                Ok(vec![])
            }
        }
    }
}
pub fn undo(hwnd: usize, done: &Done) -> Result<(), Fail> {
    let made: Vec<PathBuf> = done.made.iter().map(|v| v.1.clone()).collect();
    match &done.op {
        Op::Transfer { cut: true, .. } => {
            if done.made.iter().any(|(from, _)| exists(from)) {
                return Err(tr(
                    "W poprzednim miejscu jest już plik o tej nazwie",
                    "The old location already has a file with this name",
                )
                .into());
            }
            let old: Vec<PathBuf> = done.made.iter().map(|v| v.0.clone()).collect();
            unsafe { shell(hwnd, FO_MOVE, &made, &old, FOF_MULTIDESTFILES)? };
            if !old.iter().any(|p| exists(p)) {
                return Err(stopped());
            }
        }
        Op::Rename(_) => {
            let back: Vec<_> = done
                .made
                .iter()
                .map(|(from, to)| (to.clone(), from.clone()))
                .collect();
            rename_all(&back)?;
        }
        Op::Recycle(_) => restore(&made)?,
        _ => {
            let left: Vec<_> = made.into_iter().filter(|p| exists(p)).collect();
            if !left.is_empty() {
                unsafe { recycle(hwnd, &left)? };
            }
        }
    }
    Ok(())
}

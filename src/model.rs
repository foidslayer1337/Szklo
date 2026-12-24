use super::*;
use chrono::{DateTime, Local, NaiveDate};
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering};
pub static GENERATION: AtomicUsize = AtomicUsize::new(0);
pub struct Item {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub hidden: bool,
    pub size: Option<u64>,
    pub date: Option<DateTime<Local>>,
    pub ext: String,
}
pub fn label(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
pub fn item(path: PathBuf, m: fs::Metadata) -> Item {
    let dir = m.is_dir();
    Item {
        name: label(&path),
        ext: if dir {
            String::new()
        } else {
            path.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
        },
        path,
        dir,
        hidden: m.file_attributes() & 2 != 0,
        size: (!dir).then_some(m.len()),
        date: m.modified().ok().map(Into::into),
    }
}
pub fn bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    let mut f = n as f64;
    for unit in ["KB", "MB", "GB", "TB", "PB", "EB"] {
        f /= 1024.;
        if f < 1024. {
            return format!("{f:.1} {unit}");
        }
    }
    unreachable!()
}
pub fn day(i: &Item) -> Option<NaiveDate> {
    i.date.map(|d| d.date_naive())
}
pub fn group(i: &Item) -> String {
    let Some(d) = day(i) else {
        return tr("Brak daty", "Unknown date").into();
    };
    match (Local::now().date_naive() - d).num_days() {
        0 => tr("Dzisiaj", "Today").into(),
        1 => tr("Wczoraj", "Yesterday").into(),
        _ => d.format("%d.%m.%Y").to_string(),
    }
}
pub fn scan(
    path: &Path,
    hidden: bool,
    downloads: bool,
    sort: usize,
    rev: bool,
    g: usize,
) -> std::io::Result<Vec<Item>> {
    let mut v = vec![];
    if path.as_os_str().is_empty() {
        let drives = unsafe { GetLogicalDrives() };
        for n in 0..26 {
            if drives & (1 << n) != 0 {
                let name = format!("{}:\\", (b'A' + n) as char);
                v.push(Item {
                    path: name.clone().into(),
                    name,
                    dir: true,
                    hidden: false,
                    size: None,
                    date: None,
                    ext: String::new(),
                });
            }
        }
        return Ok(v);
    }
    for entry in fs::read_dir(path)? {
        if cancelled(g) {
            return Ok(vec![]);
        }
        let e = entry?;
        if let Ok(m) = e.metadata() {
            if hidden || m.file_attributes() & 2 == 0 {
                v.push(item(e.path(), m))
            }
        }
    }
    v.sort_by_cached_key(|i| i.name.to_lowercase());
    v.sort_by(|a, b| {
        let order = match sort {
            1 => b.date.cmp(&a.date),
            2 => b.size.cmp(&a.size),
            3 => a.ext.cmp(&b.ext),
            _ => std::cmp::Ordering::Equal,
        };
        if downloads {
            day(b).cmp(&day(a))
        } else {
            b.dir.cmp(&a.dir)
        }
        .then(if rev { order.reverse() } else { order })
    });
    if rev && sort == 0 {
        v.reverse();
        v.sort_by(|a, b| {
            if downloads {
                day(b).cmp(&day(a))
            } else {
                b.dir.cmp(&a.dir)
            }
        })
    }
    Ok(v)
}
pub fn cancelled(g: usize) -> bool {
    GENERATION.load(Ordering::Relaxed) != g
}
pub fn total(p: &Path, g: usize) -> Option<u64> {
    let mut stack = vec![p.to_owned()];
    let mut sum = 0;
    while let Some(dir) = stack.pop() {
        if cancelled(g) || fs::symlink_metadata(&dir).ok()?.file_attributes() & 0x400 != 0 {
            return None;
        }
        for e in fs::read_dir(dir).ok()? {
            if cancelled(g) {
                return None;
            }
            let e = e.ok()?;
            let m = e.metadata().ok()?;
            if m.file_attributes() & 0x400 != 0 {
                continue;
            }
            if m.is_dir() {
                stack.push(e.path())
            } else {
                sum += m.len()
            }
        }
    }
    Some(sum)
}
pub fn valid(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.chars().any(|c| c < ' ' || "\\/:*?\"<>|".contains(c))
}
pub unsafe fn known(id: &windows_sys::core::GUID, fallback: &str) -> PathBuf {
    let mut p = null_mut();
    if SHGetKnownFolderPath(id, 0, null_mut(), &mut p) >= 0 {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1
        }
        let path = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
            p, n,
        )));
        CoTaskMemFree(p.cast());
        path
    } else {
        PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(fallback)
    }
}

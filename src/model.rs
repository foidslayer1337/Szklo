//! Directory listings, sorting, search and folder sizes.
use super::*;
use chrono::{DateTime, Local, NaiveDate};
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::Win32::Globalization::*;

/// Every new listing raises this number. Older background work stops.
pub static GENERATION: AtomicUsize = AtomicUsize::new(0);
/// Stand-in path for the Recycle Bin. A colon keeps it from naming a real file.
pub const BIN: &str = "::kosz";
const REPARSE: u32 = 0x400;
/// Reading these files would download them.
const CLOUD: u32 = 0x1000 | 0x40000 | 0x400000;

pub struct Item {
    /// Stable while the listing is sorted again.
    pub id: u32,
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub hidden: bool,
    pub cloud: bool,
    pub size: Option<u64>,
    pub date: Option<DateTime<Local>>,
    pub ext: String,
    /// Free and total bytes of a drive.
    pub space: Option<(u64, u64)>,
    /// Folder of a search result, or where a deleted file came from.
    pub place: Option<String>,
    pub trash: Option<Box<trash::TrashItem>>,
}
pub fn label(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
pub fn extension(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
/// Local time. Windows is asked for the time zone once per day of the calendar, not per file.
pub fn local(t: std::time::SystemTime) -> DateTime<Local> {
    use chrono::{FixedOffset, Offset, Utc};
    thread_local! {
        static DAYS: RefCell<std::collections::HashMap<i64, Option<FixedOffset>>> = RefCell::default();
    }
    const DAY: i64 = 86400;
    let utc = DateTime::<Utc>::from(t);
    let day = utc.timestamp().div_euclid(DAY);
    let same = DAYS.with(|days| {
        *days.borrow_mut().entry(day).or_insert_with(|| {
            let at = |s| {
                Some(
                    DateTime::<Utc>::from_timestamp(s, 0)?
                        .with_timezone(&Local)
                        .offset()
                        .fix(),
                )
            };
            // None on the days when the clocks change.
            at(day * DAY).filter(|a| at(day * DAY + DAY - 1) == Some(*a))
        })
    });
    match same {
        Some(offset) => DateTime::from_naive_utc_and_offset(utc.naive_utc(), offset),
        None => utc.with_timezone(&Local),
    }
}
pub fn item(path: PathBuf, m: &fs::Metadata) -> Item {
    let dir = m.is_dir();
    let flags = m.file_attributes();
    Item {
        id: 0,
        name: label(&path),
        ext: if dir { String::new() } else { extension(&path) },
        path,
        dir,
        hidden: flags & 2 != 0,
        cloud: flags & CLOUD != 0,
        size: (!dir).then_some(m.len()),
        date: m.modified().ok().map(local),
        space: None,
        place: None,
        trash: None,
    }
}
pub fn bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    let mut f = n as f64;
    for unit in ["KB", "MB", "GB", "TB", "PB"] {
        f /= 1024.;
        // The next unit takes over before rounding would print 1024.0.
        if f < 1023.95 {
            return decimal(f, unit);
        }
    }
    decimal(f / 1024., "EB")
}
fn decimal(f: f64, unit: &str) -> String {
    let s = format!("{f:.1} {unit}");
    if EN.load(Ordering::Relaxed) {
        s
    } else {
        s.replace('.', ",")
    }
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
/// A byte key in the order of the user's language, with numbers by value.
pub fn sort_key(name: &str) -> Vec<u8> {
    let text = wide(name);
    let len = text.len() as i32 - 1;
    if len == 0 {
        return vec![];
    }
    let flags = LCMAP_SORTKEY | LINGUISTIC_IGNORECASE | SORT_DIGITSASNUMBERS | SORT_STRINGSORT;
    for flags in [flags, LCMAP_SORTKEY | LINGUISTIC_IGNORECASE] {
        let mut out = vec![0u8; name.len() * 6 + 32];
        let n = unsafe {
            LCMapStringEx(
                null(),
                flags,
                text.as_ptr(),
                len,
                out.as_mut_ptr().cast(),
                out.len() as i32,
                null(),
                null(),
                0,
            )
        };
        if n > 0 {
            out.truncate(n as usize);
            return out;
        }
    }
    name.to_lowercase().into_bytes()
}
#[derive(Clone, Copy, PartialEq)]
pub struct Order {
    /// 0 name, 1 date, 2 size, 3 type.
    pub by: usize,
    pub rev: bool,
    /// Downloads keep the entries of one day together.
    pub days: bool,
}
/// Put a listing in order. `item.id` holds the rank by name, so this never compares text.
pub fn sort(v: &mut [Item], o: Order) {
    v.sort_by(|a, b| {
        let first = if o.days {
            day(b).cmp(&day(a))
        } else {
            b.dir.cmp(&a.dir)
        };
        let order = match o.by {
            1 => b.date.cmp(&a.date),
            2 => b.size.cmp(&a.size),
            3 => a.ext.cmp(&b.ext),
            _ => a.id.cmp(&b.id),
        };
        first
            .then(if o.rev { order.reverse() } else { order })
            .then(a.id.cmp(&b.id))
    });
}
pub fn rank(v: &mut [Item]) {
    v.sort_by_cached_key(|i| sort_key(&i.name));
    for (n, i) in v.iter_mut().enumerate() {
        i.id = n as u32
    }
}
pub fn drives() -> Vec<Item> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|n| mask & (1 << n) != 0)
        .map(|n| {
            let letter = (b'A' + n) as char;
            let root = format!("{letter}:\\");
            let mut name = [0u16; 262];
            let (mut free, mut all) = (0, 0);
            let kind = unsafe { GetDriveTypeW(wide(&root).as_ptr()) };
            let ready = unsafe {
                GetVolumeInformationW(
                    wide(&root).as_ptr(),
                    name.as_mut_ptr(),
                    261,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    0,
                ) != 0
                    && GetDiskFreeSpaceExW(wide(&root).as_ptr(), &mut free, &mut all, null_mut())
                        != 0
            };
            let end = name.iter().position(|&c| c == 0).unwrap_or(0);
            let mut title = String::from_utf16_lossy(&name[..end]);
            if title.is_empty() {
                title = match kind {
                    2 => tr("Dysk wymienny", "Removable drive"),
                    4 => tr("Dysk sieciowy", "Network drive"),
                    5 => tr("Napęd CD/DVD", "CD/DVD drive"),
                    _ => tr("Dysk lokalny", "Local disk"),
                }
                .into()
            }
            Item {
                id: n as u32,
                name: format!("{title} ({letter}:)"),
                path: root.into(),
                dir: true,
                hidden: false,
                cloud: false,
                size: None,
                date: None,
                ext: String::new(),
                space: ready.then_some((free, all)),
                place: None,
                trash: None,
            }
        })
        .collect()
}
fn deleted(g: usize) -> std::io::Result<Vec<Item>> {
    let list = ops::bin().map_err(|e| std::io::Error::other(ops::bin_error(&e)))?;
    let mut v = vec![];
    for t in list {
        if cancelled(g) {
            break;
        }
        let name = t.name.to_string_lossy().into_owned();
        let file = PathBuf::from(&t.id);
        let m = fs::symlink_metadata(&file).ok();
        let dir = m.as_ref().is_some_and(|m| m.is_dir());
        v.push(Item {
            id: 0,
            ext: if dir {
                String::new()
            } else {
                extension(Path::new(&name))
            },
            // Never the original location: another file may live there now.
            path: Path::new(BIN).join(file.file_name().unwrap_or_default()),
            name,
            dir,
            hidden: false,
            cloud: false,
            size: m.filter(|_| !dir).map(|m| m.len()),
            date: DateTime::from_timestamp(t.time_deleted, 0).map(Into::into),
            space: None,
            place: Some(t.original_parent.to_string_lossy().into_owned()),
            trash: Some(Box::new(t)),
        })
    }
    Ok(v)
}
pub fn scan(path: &Path, hidden: bool, order: Order, g: usize) -> std::io::Result<Vec<Item>> {
    if path.as_os_str().is_empty() {
        return Ok(drives());
    }
    let mut v = vec![];
    if path == Path::new(BIN) {
        v = deleted(g)?
    } else {
        for entry in fs::read_dir(path)? {
            if cancelled(g) {
                return Ok(vec![]);
            }
            // One unreadable entry must not hide the rest of the folder.
            let Ok(e) = entry else { continue };
            if let Ok(m) = e.metadata() {
                if hidden || m.file_attributes() & 2 == 0 {
                    v.push(item(e.path(), &m))
                }
            }
        }
    }
    rank(&mut v);
    sort(&mut v, order);
    Ok(v)
}
pub fn cancelled(g: usize) -> bool {
    GENERATION.load(Ordering::Relaxed) != g
}
/// Bytes below a folder. Entries that cannot be read are left out.
pub fn total(p: &Path, stop: &dyn Fn() -> bool) -> Option<u64> {
    let mut stack = vec![p.to_owned()];
    let mut sum = 0;
    if fs::symlink_metadata(p).ok()?.file_attributes() & REPARSE != 0 {
        return None;
    }
    fs::read_dir(p).ok()?;
    while let Some(dir) = stack.pop() {
        let Ok(list) = fs::read_dir(dir) else {
            continue;
        };
        for e in list.flatten() {
            if stop() {
                return None;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                if m.file_attributes() & REPARSE == 0 {
                    stack.push(e.path())
                }
            } else {
                sum += m.len()
            }
        }
    }
    Some(sum)
}
/// Words that must all appear, or patterns with `*` and `?`.
pub struct Query(Vec<Vec<char>>, bool);
impl Query {
    pub fn new(s: &str) -> Self {
        let s = s.trim().to_lowercase();
        let wild = s.contains(['*', '?']);
        if wild {
            Self(vec![s.chars().collect()], true)
        } else {
            Self(
                s.split_whitespace().map(|w| w.chars().collect()).collect(),
                false,
            )
        }
    }
    pub fn matches(&self, name: &str) -> bool {
        if self.0.is_empty() {
            return true;
        }
        let name: Vec<char> = name.to_lowercase().chars().collect();
        self.0.iter().all(|w| {
            if self.1 {
                wildcard(w, &name)
            } else {
                name.windows(w.len()).any(|v| v == &w[..])
            }
        })
    }
}
fn wildcard(p: &[char], s: &[char]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut star = None;
    while j < s.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1
        } else if i < p.len() && (p[i] == '?' || p[i] == s[j]) {
            i += 1;
            j += 1
        } else if let Some((a, b)) = star {
            star = Some((a, b + 1));
            i = a + 1;
            j = b + 1
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}
pub const FOUND_LIMIT: usize = 20_000;
/// Look through all folders below `root`, handing over results in batches.
pub fn search(root: &Path, q: &Query, hidden: bool, g: usize, mut send: impl FnMut(Vec<Item>)) {
    let mut stack = std::collections::VecDeque::from([root.to_owned()]);
    let mut batch = vec![];
    let mut count = 0;
    let mut last = std::time::Instant::now();
    while let Some(dir) = stack.pop_front() {
        let Ok(list) = fs::read_dir(&dir) else {
            continue;
        };
        for e in list.flatten() {
            if cancelled(g) {
                return;
            }
            let Ok(m) = e.metadata() else { continue };
            if !hidden && m.file_attributes() & 2 != 0 {
                continue;
            }
            if m.is_dir() && m.file_attributes() & REPARSE == 0 {
                stack.push_back(e.path())
            }
            if q.matches(&e.file_name().to_string_lossy()) {
                let mut i = item(e.path(), &m);
                let below = dir.strip_prefix(root).unwrap_or(&dir);
                i.place = Some(below.to_string_lossy().into_owned());
                i.id = count as u32;
                batch.push(i);
                count += 1;
                if count >= FOUND_LIMIT {
                    send(batch);
                    return;
                }
            }
        }
        if !batch.is_empty() && last.elapsed().as_millis() > 120 {
            send(std::mem::take(&mut batch));
            last = std::time::Instant::now()
        }
    }
    if !batch.is_empty() {
        send(batch)
    }
}
pub fn valid(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let device = |list: [&str; 4]| list.iter().any(|d| stem.eq_ignore_ascii_case(d));
    let port = stem.len() == 4
        && stem.is_char_boundary(3)
        && ["com", "lpt"]
            .iter()
            .any(|p| stem[..3].eq_ignore_ascii_case(p))
        && matches!(stem.as_bytes()[3], b'1'..=b'9');
    !name.is_empty()
        && name.encode_utf16().count() <= 255
        && !device(["con", "prn", "aux", "nul"])
        && !port
        && !name.ends_with([' ', '.'])
        && !name.chars().any(|c| c < ' ' || "\\/:*?\"<>|".contains(c))
}
/// `name (n)` with the extension at the end.
pub fn numbered_name(name: &str, n: u32) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    format!("{stem} ({n}){ext}")
}
/// `name`, or `name (2)` and so on when that exists.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if fs::symlink_metadata(&path).is_err() {
        return path;
    }
    (2..)
        .map(|n| dir.join(numbered_name(name, n)))
        .find(|p| fs::symlink_metadata(p).is_err())
        .unwrap()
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

use super::*;
use std::collections::{HashMap, HashSet, VecDeque};

pub struct Icon(usize);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0 as HICON);
        }
    }
}
impl Icon {
    pub unsafe fn duplicate(handle: HICON) -> Option<Self> {
        let copy = CopyIcon(handle);
        if copy.is_null() {
            None
        } else {
            Some(Self(copy as usize))
        }
    }
    pub fn handle(&self) -> HICON {
        self.0 as HICON
    }
    unsafe fn fetch(ext: &str) -> Option<Self> {
        let (name, attr) = if ext == "/" {
            ("Folder".to_owned(), FILE_ATTRIBUTE_DIRECTORY)
        } else {
            (format!("sample.{ext}"), FILE_ATTRIBUTE_NORMAL)
        };
        let mut info: SHFILEINFOW = zeroed();
        let result = SHGetFileInfoW(
            wide(name).as_ptr(),
            attr,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        );
        if result == 0 || info.hIcon.is_null() {
            None
        } else {
            Some(Self(info.hIcon as usize))
        }
    }
}
const LIMIT: usize = 160;
pub struct Cache {
    icons: HashMap<String, Option<Icon>>,
    order: VecDeque<String>,
    pending: HashSet<String>,
    queue: SyncSender<String>,
}
impl Cache {
    pub fn new(wake: Wake) -> Self {
        let (queue, rx) = sync_channel::<String>(64);
        thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut child = Command::new(match std::env::current_exe() {
                    Ok(path) => path,
                    Err(_) => return,
                })
                .arg("--icon-worker")
                .creation_flags(0x08000000)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .ok();
                let mut key = first;
                loop {
                    let icon = child.as_mut().and_then(|p| request(p, &key).ok().flatten());
                    if wake.send(Event::IconReady(key, icon)).is_err() {
                        break;
                    }
                    match rx.recv_timeout(std::time::Duration::from_millis(450)) {
                        Ok(next) => key = next,
                        Err(_) => break,
                    }
                }
                if let Some(mut p) = child {
                    let _ = p.wait();
                }
            }
        });
        Self {
            icons: HashMap::new(),
            order: VecDeque::new(),
            pending: HashSet::new(),
            queue,
        }
    }
    pub fn accept(&mut self, key: String, icon: Option<Icon>) {
        self.pending.remove(&key);
        if self.order.len() >= LIMIT {
            if let Some(old) = self.order.pop_front() {
                self.icons.remove(&old);
            }
        }
        self.order.push_back(key.clone());
        self.icons.insert(key, icon);
    }
    pub fn get(&mut self, i: &Item) -> Option<HICON> {
        if i.dir && i.path.parent().is_none() {
            return None;
        }
        let key = if i.dir { "/" } else { i.ext.as_str() };
        if let Some(value) = self.icons.get(key) {
            return value.as_ref().map(Icon::handle);
        }
        if !self.pending.contains(key) && self.queue.try_send(key.to_owned()).is_ok() {
            self.pending.insert(key.to_owned());
        }
        None
    }
}

use std::{
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
};
const BYTES: usize = 32 * 32 * 4;

// Only the opt-in Windows style runs a Shell lookup. Keep its DLLs out of the UI process.
pub fn worker() {
    unsafe {
        let init = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        let _ = serve();
        if init >= 0 {
            CoUninitialize()
        }
    }
}
unsafe fn serve() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let Some(c) = Canvas::new(null_mut(), 32, 32, 1., (-1, -1)) else {
        return Ok(());
    };
    let mut len = [0; 2];
    while input.read_exact(&mut len).is_ok() {
        let n = u16::from_le_bytes(len) as usize;
        if n > 1024 {
            break;
        }
        let mut key = [0; 1024];
        input.read_exact(&mut key[..n])?;
        let Ok(ext) = std::str::from_utf8(&key[..n]) else {
            break;
        };
        if ext != "/" && ext.contains(['/', '\\', ':', '\0']) {
            break;
        }
        let mut buf = [0u8; BYTES];
        if let Some(icon) = Icon::fetch(ext) {
            // Two backgrounds recover coverage even for legacy AND-mask icons.
            c.rect([0, 0, 32, 32], 0, 0);
            c.icon(icon.handle(), 0, 0, 32);
            GdiFlush();
            buf.copy_from_slice(c.pixels());
            c.rect([0, 0, 32, 32], 0xffffff, 0);
            c.icon(icon.handle(), 0, 0, 32);
            GdiFlush();
            for (p, w) in buf
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(c.pixels().as_chunks::<4>().0)
            {
                p[3] = 255 - w[0].saturating_sub(p[0]);
            }
        }
        out.write_all(&buf)?;
        out.flush()?;
    }
    Ok(())
}
fn request(p: &mut Child, key: &str) -> io::Result<Option<Icon>> {
    if key.len() > 1024 {
        return Ok(None);
    }
    let input = p.stdin.as_mut().unwrap();
    input.write_all(&(key.len() as u16).to_le_bytes())?;
    input.write_all(key.as_bytes())?;
    let mut pixels = [0u8; BYTES];
    p.stdout.as_mut().unwrap().read_exact(&mut pixels)?;
    Ok(from_pixels(&pixels))
}
fn from_pixels(pixels: &[u8; BYTES]) -> Option<Icon> {
    if pixels.iter().all(|&x| x == 0) {
        return None;
    }
    unsafe {
        let color = CreateBitmap(32, 32, 1, 32, pixels.as_ptr().cast());
        let mask = CreateBitmap(32, 32, 1, 1, [0u8; 128].as_ptr().cast());
        let info = ICONINFO {
            fIcon: 1,
            hbmColor: color,
            hbmMask: mask,
            ..zeroed()
        };
        let h = if color.is_null() || mask.is_null() {
            null_mut()
        } else {
            CreateIconIndirect(&info)
        };
        DeleteObject(color);
        DeleteObject(mask);
        (!h.is_null()).then(|| Icon(h as usize))
    }
}

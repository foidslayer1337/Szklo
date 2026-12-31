//! Thumbnails and Windows icons. A short-lived copy of Szkło asks the Shell for them,
//! so codecs and extensions never load into, slow down or crash the window.
use super::*;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    /// The 32 pixel icon of a file extension, `/` for folders.
    Ext(String),
    /// A picture of one file. `stamp` changes with its content.
    File {
        path: PathBuf,
        stamp: i64,
        side: u16,
        /// Accept the program icon where no thumbnail exists.
        icon: bool,
    },
}
#[derive(Default)]
struct Queue {
    list: VecDeque<Key>,
    closed: bool,
}
struct Slot {
    image: Option<Rc<Bitmap>>,
    used: u64,
}
pub struct Thumbs {
    slots: HashMap<Key, Slot>,
    bytes: usize,
    clock: u64,
    want: Vec<Key>,
    asked: HashSet<Key>,
    shared: Arc<(Mutex<Queue>, Condvar)>,
}
const LIMIT: usize = 40 << 20;
const QUEUE: usize = 160;
impl Thumbs {
    pub fn new(wake: Wake) -> Self {
        let shared: Arc<(Mutex<Queue>, Condvar)> = Default::default();
        let queue = shared.clone();
        thread::spawn(move || serve_queue(&queue, wake));
        Self {
            slots: HashMap::new(),
            bytes: 0,
            clock: 0,
            want: vec![],
            asked: HashSet::new(),
            shared,
        }
    }
    /// The picture, or None while it loads and when there is none.
    pub fn get(&mut self, key: Key) -> Option<Rc<Bitmap>> {
        self.clock += 1;
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.used = self.clock;
            return slot.image.clone();
        }
        if self.asked.insert(key.clone()) {
            self.want.push(key)
        }
        None
    }
    /// Hand over what the last frame missed. The newest requests go first.
    pub fn flush(&mut self) {
        if self.want.is_empty() {
            return;
        }
        let mut q = self.shared.0.lock().unwrap();
        for key in self.want.drain(..).rev() {
            q.list.push_front(key)
        }
        while q.list.len() > QUEUE {
            if let Some(old) = q.list.pop_back() {
                self.asked.remove(&old);
            }
        }
        self.shared.1.notify_one();
    }
    pub fn accept(&mut self, key: Key, image: Option<Bitmap>) {
        self.asked.remove(&key);
        self.clock += 1;
        self.bytes += image.as_ref().map_or(0, |b| b.px.len() * 4);
        let slot = Slot {
            image: image.map(Rc::new),
            used: self.clock,
        };
        if let Some(old) = self.slots.insert(key, slot) {
            self.bytes -= old.image.map_or(0, |b| b.px.len() * 4)
        }
        if self.bytes > LIMIT || self.slots.len() > 6000 {
            // Drop the older half at once, so this stays rare.
            let mut ages: Vec<u64> = self.slots.values().map(|s| s.used).collect();
            ages.sort_unstable();
            let limit = ages[ages.len() / 2];
            let bytes = &mut self.bytes;
            self.slots.retain(|_, s| {
                let keep = s.used >= limit;
                if !keep {
                    *bytes -= s.image.as_ref().map_or(0, |b| b.px.len() * 4)
                }
                keep
            });
        }
    }
    pub fn clear(&mut self) {
        self.slots.clear();
        self.bytes = 0
    }
}
impl Drop for Thumbs {
    fn drop(&mut self) {
        if let Ok(mut q) = self.shared.0.lock() {
            q.closed = true;
            q.list.clear();
        }
        self.shared.1.notify_one();
    }
}
struct Helper {
    child: Child,
    replies: Receiver<Option<Bitmap>>,
}
impl Helper {
    fn start() -> io::Result<Self> {
        if cfg!(test) {
            // The test program is not a helper. tests/icons.rs checks the real one.
            return Err(io::ErrorKind::Unsupported.into());
        }
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--icon-worker")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut out = child.stdout.take().unwrap();
        let (tx, replies) = channel();
        thread::spawn(move || {
            while let Ok(image) = receive(&mut out) {
                if tx.send(image).is_err() {
                    break;
                }
            }
        });
        Ok(Self { child, replies })
    }
    /// Err means the helper is stuck or gone.
    fn ask(&mut self, key: &Key) -> Result<Option<Bitmap>, ()> {
        let input = self.child.stdin.as_mut().ok_or(())?;
        input
            .write_all(&encode(key))
            .and_then(|_| input.flush())
            .map_err(|_| ())?;
        self.replies
            .recv_timeout(Duration::from_secs(8))
            .map_err(|_| ())
    }
}
impl Drop for Helper {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn serve_queue(shared: &(Mutex<Queue>, Condvar), wake: Wake) {
    let mut helper: Option<Helper> = None;
    loop {
        let mut q = shared.0.lock().unwrap();
        let key = loop {
            if q.closed {
                return;
            }
            if let Some(key) = q.list.pop_front() {
                break key;
            }
            q = if helper.is_some() {
                let (q, wait) = shared
                    .1
                    .wait_timeout(q, Duration::from_millis(1500))
                    .unwrap();
                if wait.timed_out() && q.list.is_empty() {
                    helper = None
                }
                q
            } else {
                shared.1.wait(q).unwrap()
            };
        };
        drop(q);
        if helper.is_none() {
            helper = Helper::start().ok()
        }
        let image = match helper.as_mut().map(|h| h.ask(&key)) {
            Some(Ok(image)) => image,
            _ => {
                helper = None;
                None
            }
        };
        if wake.send(Event::Thumb(key, image)).is_err() {
            return;
        }
    }
}
/// kind, side, length in bytes, UTF-16 text.
fn encode(key: &Key) -> Vec<u8> {
    let (kind, side, text) = match key {
        Key::Ext(e) => (0u8, 32, wide(e)),
        Key::File {
            path, side, icon, ..
        } => (1 + *icon as u8, *side, wide(path)),
    };
    let text = &text[..text.len() - 1];
    let mut out = vec![kind];
    out.extend(side.to_le_bytes());
    out.extend((text.len() as u32 * 2).to_le_bytes());
    out.extend(text.iter().flat_map(|c| c.to_le_bytes()));
    out
}
fn receive(from: &mut impl Read) -> io::Result<Option<Bitmap>> {
    let mut head = [0u8; 4];
    from.read_exact(&mut head)?;
    let w = u16::from_le_bytes([head[0], head[1]]) as i32;
    let h = u16::from_le_bytes([head[2], head[3]]) as i32;
    if w == 0 || h == 0 {
        return Ok(None);
    }
    let mut data = vec![0u8; (w * h * 4) as usize];
    from.read_exact(&mut data)?;
    Ok(Some(Bitmap {
        w,
        h,
        px: data
            .as_chunks()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect(),
    }))
}

/// Entry point of the helper process. It ends when the window closes the pipe.
pub fn worker() {
    unsafe {
        let init = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        let _ = answer();
        if init >= 0 {
            CoUninitialize()
        }
    }
}
unsafe fn answer() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    loop {
        let mut head = [0u8; 7];
        input.read_exact(&mut head)?;
        let side = u16::from_le_bytes([head[1], head[2]]).clamp(16, 2048) as i32;
        let len = u32::from_le_bytes([head[3], head[4], head[5], head[6]]) as usize;
        if len > 1 << 17 {
            return Ok(());
        }
        let mut text = vec![0u8; len];
        input.read_exact(&mut text)?;
        let text: Vec<u16> = text
            .as_chunks()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let name = std::ffi::OsString::from_wide(&text);
        let image = match head[0] {
            0 => extension_icon(&name.to_string_lossy()),
            kind => {
                let path = Path::new(&name);
                picture(path, side, kind == 2)
                    .filter(|b| b.w.max(b.h) >= 16)
                    .or_else(|| decode(path, side))
            }
        };
        match image {
            Some(b) => {
                out.write_all(&(b.w as u16).to_le_bytes())?;
                out.write_all(&(b.h as u16).to_le_bytes())?;
                let bytes: Vec<u8> = b.px.iter().flat_map(|p| p.to_le_bytes()).collect();
                out.write_all(&bytes)?
            }
            None => out.write_all(&[0; 4])?,
        }
        out.flush()?;
    }
}
unsafe fn picture(path: &Path, side: i32, icon: bool) -> Option<Bitmap> {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::SIZE as Size,
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT,
                SIIGBF_THUMBNAILONLY,
            },
        },
    };
    let factory: IShellItemImageFactory =
        SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
    let flags = if icon {
        SIIGBF_RESIZETOFIT
    } else {
        SIIGBF_THUMBNAILONLY
    };
    let handle = factory.GetImage(Size { cx: side, cy: side }, flags).ok()?;
    let image = read(handle.0 as HBITMAP);
    DeleteObject(handle.0 as HGDIOBJ);
    image
}
/// Images the Shell has no thumbnail for, straight from the Windows codecs.
unsafe fn decode(path: &Path, side: i32) -> Option<Bitmap> {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::GENERIC_READ,
            Graphics::Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
                WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
                WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
            },
            System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        },
    };
    const KNOWN: [&str; 14] = [
        "png", "jpg", "jpeg", "jfif", "gif", "bmp", "ico", "tif", "tiff", "webp", "avif", "heic",
        "jxl", "dds",
    ];
    if !KNOWN.contains(&extension(path).as_str()) {
        return None;
    }
    let wic: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let decoder = wic
        .CreateDecoderFromFilename(
            PCWSTR(wide(path).as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )
        .ok()?;
    let frame = decoder.GetFrame(0).ok()?;
    let (mut w, mut h) = (0, 0);
    frame.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    let shrink = (side as f64 / w.max(h) as f64).min(1.);
    let fit = |n: u32| ((n as f64 * shrink).round() as u32).max(1);
    let (w, h) = (fit(w), fit(h));
    let scaler = wic.CreateBitmapScaler().ok()?;
    scaler
        .Initialize(&frame, w, h, WICBitmapInterpolationModeFant)
        .ok()?;
    let converter = wic.CreateFormatConverter().ok()?;
    converter
        .Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
    let mut data = vec![0u8; (w * h * 4) as usize];
    converter
        .CopyPixels(std::ptr::null(), w * 4, &mut data)
        .ok()?;
    Some(Bitmap {
        w: w as i32,
        h: h as i32,
        px: data
            .as_chunks()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect(),
    })
}
/// Copy a GDI bitmap into premultiplied pixels.
unsafe fn read(handle: HBITMAP) -> Option<Bitmap> {
    let mut b: BITMAP = zeroed();
    let size = size_of::<BITMAP>() as i32;
    if GetObjectW(handle, size, &mut b as *mut _ as _) == 0
        || !(1..=4096).contains(&b.bmWidth)
        || !(1..=4096).contains(&b.bmHeight)
    {
        return None;
    }
    let (w, h) = (b.bmWidth, b.bmHeight);
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = 40;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut px = vec![0u32; (w * h) as usize];
    let dc = CreateCompatibleDC(null_mut());
    let rows = GetDIBits(
        dc,
        handle,
        0,
        h as u32,
        px.as_mut_ptr().cast(),
        &mut info,
        DIB_RGB_COLORS,
    );
    DeleteDC(dc);
    if rows == 0 {
        return None;
    }
    // Bitmaps without an alpha channel report zero everywhere.
    let opaque = b.bmBitsPixel < 32 || px.iter().all(|p| p >> 24 == 0);
    for p in &mut px {
        if opaque {
            *p |= 0xff000000
        } else {
            let a = *p >> 24;
            let part = |s: u32| (*p >> s & 255).min(a) << s;
            *p = a << 24 | part(16) | part(8) | part(0)
        }
    }
    Some(Bitmap { w, h, px })
}
unsafe fn extension_icon(ext: &str) -> Option<Bitmap> {
    let (name, attr) = if ext == "/" {
        ("Folder".to_owned(), FILE_ATTRIBUTE_DIRECTORY)
    } else {
        (format!("sample.{ext}"), FILE_ATTRIBUTE_NORMAL)
    };
    let mut info: SHFILEINFOW = zeroed();
    let ok = SHGetFileInfoW(
        wide(name).as_ptr(),
        attr,
        &mut info,
        size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
    );
    if ok == 0 || info.hIcon.is_null() {
        return None;
    }
    // Drawn on black and on white, the difference is the transparency.
    let paint = |color| {
        let dc = CreateCompatibleDC(null_mut());
        let mut head: BITMAPINFO = zeroed();
        head.bmiHeader.biSize = 40;
        head.bmiHeader.biWidth = 32;
        head.bmiHeader.biHeight = -32;
        head.bmiHeader.biPlanes = 1;
        head.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &head, 0, &mut bits, null_mut(), 0);
        if bmp.is_null() {
            DeleteDC(dc);
            return vec![0u32; 1024];
        }
        let old = SelectObject(dc, bmp);
        PatBlt(dc, 0, 0, 32, 32, color);
        DrawIconEx(dc, 0, 0, info.hIcon, 32, 32, 0, null_mut(), DI_NORMAL);
        GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u32, 1024).to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        px
    };
    let (black, white) = (paint(BLACKNESS), paint(WHITENESS));
    DestroyIcon(info.hIcon);
    let px: Vec<u32> = black
        .iter()
        .zip(&white)
        .map(|(b, w)| {
            let a = 255 - (w >> 8 & 255).saturating_sub(b >> 8 & 255);
            let part = |s: u32| (b >> s & 255).min(a) << s;
            a << 24 | part(16) | part(8) | part(0)
        })
        .collect();
    px.iter()
        .any(|&p| p >> 24 != 0)
        .then_some(Bitmap { w: 32, h: 32, px })
}

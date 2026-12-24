//! Resim (WIC), GIF ve video (Media Foundation) kaynaklari.
//! Her tur icin bellekte yalnizca gosterilen kare tutulur.

use core::ffi::c_void;
use std::path::Path;

use rusttb_engine::{gif::Gif, Config, Frame, Key};
use windows::core::{Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

use crate::util::wide;

pub enum Media {
    Image { px: Vec<u32>, w: usize, h: usize },
    Gif { gif: Box<Gif>, due: f64 },
    Video(Box<Video>),
}

/// Resmin acildigi kosullar; biri degisince yeniden yuklenir.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Source {
    pub file: String,
    pub w: usize,
    pub h: usize,
    pub fit: i32,
    pub pos_y: i32,
}

impl Source {
    pub fn of(c: &Config, w: usize, h: usize) -> Source {
        Source { file: c.file.clone(), w, h, fit: c.get(Key::Fit), pos_y: c.get(Key::PosY) }
    }
}

const VIDEO_EXT: [&str; 8] = ["mp4", "m4v", "mov", "wmv", "avi", "mkv", "webm", "mpg"];

impl Media {
    pub fn open(s: &Source, now: f64) -> Result<Media, String> {
        if s.file.is_empty() {
            return Err("Henüz bir dosya seçilmedi".into());
        }
        let ext = Path::new(&s.file).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "gif" {
            let data = std::fs::read(&s.file).map_err(|_| "Dosya açılamadı".to_string())?;
            let mut gif = Gif::new(data).ok_or("GIF okunamadı")?;
            let d = gif.next_frame().ok_or("GIF okunamadı")?;
            return Ok(Media::Gif { gif: Box::new(gif), due: now + d as f64 });
        }
        if VIDEO_EXT.contains(&ext.as_str()) {
            return Video::open(s, now).map(|v| Media::Video(Box::new(v))).map_err(|e| format!("Video açılamadı ({e})"));
        }
        let (px, w, h) = unsafe { image(s) }.map_err(|e| format!("Resim açılamadı ({:08X})", e.code().0))?;
        Ok(Media::Image { px, w, h })
    }

    pub fn moving(&self) -> bool {
        !matches!(self, Media::Image { .. })
    }

    /// Zamani gelen kareyi cozer.
    pub fn advance(&mut self, now: f64) {
        match self {
            Media::Image { .. } => {}
            Media::Gif { gif, due } => {
                // Uzun duraklamadan sonra kareleri art arda cozmeye calisma.
                if now - *due > 1.0 {
                    *due = now;
                }
                while *due <= now {
                    match gif.next_frame() {
                        Some(d) => *due += d.max(0.01) as f64,
                        None => return,
                    }
                }
            }
            Media::Video(v) => v.advance(now),
        }
    }

    pub fn frame(&self) -> Frame<'_> {
        match self {
            Media::Image { px, w, h } => Frame { px, w: *w, h: *h },
            Media::Gif { gif, .. } => Frame { px: &gif.canvas, w: gif.w, h: gif.h },
            Media::Video(v) => Frame { px: &v.px, w: v.w, h: v.h },
        }
    }
}

/// Resmi tam gereken boyutta cozer; "kapla" modunda yalnizca gorunen serit okunur.
unsafe fn image(s: &Source) -> windows::core::Result<(Vec<u32>, usize, usize)> {
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let path = wide(&s.file);
    let dec = f.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
    let src = dec.GetFrame(0)?;
    let (mut iw, mut ih) = (0u32, 0u32);
    src.GetSize(&mut iw, &mut ih)?;
    let (bw, bh) = (s.w.max(1) as f64, s.h.max(1) as f64);
    let (kw, kh) = (bw / iw as f64, bh / ih as f64);
    let (kx, ky) = match s.fit {
        0 => (kw.max(kh), kw.max(kh)),
        2 => (kw, kh),
        _ => (kh, kh),
    };
    let tw = ((iw as f64 * kx).round() as u32).clamp(1, 16384);
    let th = ((ih as f64 * ky).round() as u32).clamp(1, 16384);
    let scaled = f.CreateBitmapScaler()?;
    scaled.Initialize(&src, tw, th, WICBitmapInterpolationModeFant)?;
    let conv = f.CreateFormatConverter()?;
    conv.Initialize(&scaled, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let h = th.min(s.h.max(1) as u32);
    let y = ((th - h) as f32 * s.pos_y as f32 / 100.0) as i32;
    let mut px = vec![0u32; (tw * h) as usize];
    let bytes = core::slice::from_raw_parts_mut(px.as_mut_ptr() as *mut u8, px.len() * 4);
    let rc = WICRect { X: 0, Y: y, Width: tw as i32, Height: h as i32 };
    conv.CopyPixels(&rc, tw * 4, bytes)?;
    Ok((px, tw as usize, h as usize))
}

// ---------------------------------------------------------------------------
// Video
// ---------------------------------------------------------------------------

/// Media Foundation "N" surumlerinde bulunmaz; bu yuzden islevler calisma
/// aninda yuklenir (yoksa exe hic acilmazdi).
struct Mf {
    media_type: unsafe extern "system" fn(*mut *mut c_void) -> HRESULT,
    attributes: unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT,
    reader: unsafe extern "system" fn(PCWSTR, *mut c_void, *mut *mut c_void) -> HRESULT,
}

fn mf() -> Option<&'static Mf> {
    use windows_sys::Win32::System::LibraryLoader::*;
    static M: std::sync::OnceLock<Option<Mf>> = std::sync::OnceLock::new();
    M.get_or_init(|| unsafe {
        let load = |n: &str| LoadLibraryExW(wide(n).as_ptr(), core::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let (a, b) = (load("mfplat.dll"), load("mfreadwrite.dll"));
        if a.is_null() || b.is_null() {
            return None;
        }
        type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
        let start: Startup = core::mem::transmute(GetProcAddress(a, c"MFStartup".as_ptr() as _)?);
        if start(MF_VERSION, 1).is_err() {
            return None;
        }
        Some(Mf {
            media_type: core::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(a, c"MFCreateMediaType".as_ptr() as _)?),
            attributes: core::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(a, c"MFCreateAttributes".as_ptr() as _)?),
            reader: core::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(b, c"MFCreateSourceReaderFromURL".as_ptr() as _)?),
        })
    })
    .as_ref()
}

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

pub struct Video {
    reader: IMFSourceReader,
    pub px: Vec<u32>,
    pub w: usize,
    pub h: usize,
    flip: bool,
    /// Videonun 0. saniyesinin duvar saati karsiligi.
    base: f64,
    /// Gosterilen karenin zamani (sn).
    shown: f64,
    /// Cozulmus ama zamani gelmemis kare.
    next: Option<(f64, IMFSample)>,
    failed: bool,
}

impl Video {
    fn open(s: &Source, now: f64) -> Result<Video, String> {
        let m = mf().ok_or("Media Foundation yok")?;
        unsafe { Self::open_with(m, s, now) }.map_err(|e| format!("{:08X}", e.code().0))
    }

    unsafe fn open_with(m: &Mf, s: &Source, now: f64) -> windows::core::Result<Video> {
        let mut p = core::ptr::null_mut();
        (m.attributes)(&mut p, 2).ok()?;
        let attr = IMFAttributes::from_raw(p);
        attr.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let path = wide(&s.file);
        let mut p = core::ptr::null_mut();
        (m.reader)(PCWSTR(path.as_ptr()), attr.as_raw(), &mut p).ok()?;
        let reader = IMFSourceReader::from_raw(p);
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(VIDEO, true)?;
        let size = reader.GetCurrentMediaType(VIDEO)?.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (nw, nh) = ((size >> 32) as f64, (size & 0xFFFF_FFFF) as f64);

        // Kareyi mumkunse dogrudan gorev cubugu genisliginde iste (daha az RAM).
        let k = if s.fit == 0 { (s.w as f64 / nw).max(s.h as f64 / nh) } else { s.h as f64 / nh };
        let k = k.min(1.0);
        let even = |v: f64| ((v / 2.0).ceil() as u64 * 2).max(16);
        let small = (even(nw * k) << 32) | even(nh * k);
        let set = |size: Option<u64>| -> windows::core::Result<()> {
            let mut p = core::ptr::null_mut();
            (m.media_type)(&mut p).ok()?;
            let t = IMFMediaType::from_raw(p);
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            if let Some(s) = size {
                t.SetUINT64(&MF_MT_FRAME_SIZE, s)?;
            }
            reader.SetCurrentMediaType(VIDEO, None, &t)
        };
        if k >= 1.0 || set(Some(small)).is_err() {
            set(None)?;
        }
        let t = reader.GetCurrentMediaType(VIDEO)?;
        let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let flip = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).is_ok_and(|v| (v as i32) < 0);
        let mut v = Video {
            reader,
            px: Vec::new(),
            w: (size >> 32) as usize,
            h: (size & 0xFFFF_FFFF) as usize,
            flip,
            base: now,
            shown: 0.0,
            next: None,
            failed: false,
        };
        match v.read()? {
            Some((t, smp)) => {
                v.base = now - t;
                v.show(t, &smp)?;
            }
            None => return Err(windows::core::Error::from_hresult(HRESULT(0xC00D_36B2u32 as i32))),
        }
        Ok(v)
    }

    /// Siradaki kare; dosya bittiyse `None`.
    unsafe fn read(&mut self) -> windows::core::Result<Option<(f64, IMFSample)>> {
        // Bazi cozuculer once bos ornek dondurur.
        for _ in 0..64 {
            let (mut flags, mut ts, mut smp) = (0u32, 0i64, None);
            self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut smp))?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(None);
            }
            if let Some(s) = smp {
                return Ok(Some((ts as f64 / 1e7, s)));
            }
        }
        Ok(None)
    }

    unsafe fn show(&mut self, t: f64, smp: &IMFSample) -> windows::core::Result<()> {
        let buf = smp.ConvertToContiguousBuffer()?;
        let (mut p, mut len) = (core::ptr::null_mut(), 0u32);
        buf.Lock(&mut p, None, Some(&mut len))?;
        let n = self.w * self.h;
        if len as usize >= n * 4 {
            self.px.resize(n, 0);
            let src = core::slice::from_raw_parts(p as *const u32, n);
            for y in 0..self.h {
                let sy = if self.flip { self.h - 1 - y } else { y };
                let (d, s) = (&mut self.px[y * self.w..(y + 1) * self.w], &src[sy * self.w..(sy + 1) * self.w]);
                // RGB32'de alfa baytinin degeri tanimsizdir.
                d.iter_mut().zip(s).for_each(|(d, s)| *d = *s | 0xFF00_0000);
            }
        }
        self.shown = t;
        buf.Unlock()
    }

    fn advance(&mut self, now: f64) {
        if !self.failed && unsafe { self.step(now) }.is_err() {
            self.failed = true;
        }
    }

    unsafe fn step(&mut self, now: f64) -> windows::core::Result<()> {
        // Duraklama ya da yavas cozme sonrasi kaldigi yerden devam et.
        if now - self.base - self.shown > 0.5 {
            self.base = now - self.shown - 0.04;
        }
        let mut last = None;
        for _ in 0..8 {
            let (t, s) = match self.next.take() {
                Some(x) => x,
                None => match self.read()? {
                    Some(x) => x,
                    None => {
                        self.reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64))?;
                        self.base = now;
                        self.shown = 0.0;
                        break;
                    }
                },
            };
            if t > now - self.base {
                self.next = Some((t, s));
                break;
            }
            last = Some((t, s));
        }
        if let Some((t, s)) = last {
            self.show(t, &s)?;
        }
        Ok(())
    }
}

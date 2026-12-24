//! Ayarlar penceresi. Denetimlerin tamami kendi cizimimizdir: her boyamada
//! sayfa bastan dizilir ve tiklama alanlari yeniden toplanir.

use core::ptr::{null, null_mut};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Instant;

use rusttb_engine::canvas::{hsv, rgb, sd_round, to_u32, Canvas, Rgb};
use rusttb_engine::config::SCENES;
use rusttb_engine::presets::PRESETS;
use rusttb_engine::{fx::BANDS, render, style::FONTS, Config, Input, Key, Key::*, Kind, Renderer};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::tweaks::{self, Tweak};
use crate::util::{self, from_wide, wide};
use crate::{cfg, change, data_dir, link, overlay, taskbar, Link};

const CLASS: &str = "RustTB_Settings2";
const T_ANIM: usize = 1;

const BG: u32 = 0x13151B;
const SIDE: u32 = 0x0D0F14;
const CARD: u32 = 0x1C1F28;
const CARD_HOT: u32 = 0x252935;
const TRACK: u32 = 0x363C4A;
const ACCENT: u32 = 0x22E6A8;
const TEXT: u32 = 0xF1F4F9;
const MUTED: u32 = 0x99A2B3;
const WARN: u32 = 0xFFB454;

const PAGES: [(&str, u16); 6] = [
    ("Sahneler", 0xE790),
    ("Temalar", 0xE771),
    ("Cam ve şekil", 0xE7C4),
    ("Simgeler", 0xECAA),
    ("Saat ve tepsi", 0xE823),
    ("Davranış", 0xE713),
];

const SIDE_W: f32 = 216.0;
const HEAD_H: f32 = 142.0;

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Page(usize),
    Scene(i32),
    Preset(usize),
    Mine(PathBuf),
    Slider(Key),
    Toggle(Key),
    Choose(Key, i32),
    /// Renk satirini ac/kapat.
    Pick(Key),
    Hsv(Key, usize),
    Swatch(Key, u32),
    Tweak(Tweak, u32),
    Browse,
    SaveTheme,
    Import,
    Export,
    Random,
    Reset,
    RestartExplorer,
}

enum Row {
    Head(&'static str),
    Slider(Key, &'static str, &'static str),
    Toggle(Key, &'static str, &'static str),
    Seg(Key, &'static str, &'static [&'static str]),
    Color(Key, &'static str),
    Tweak(Tweak, &'static str, &'static [&'static str]),
    Buttons(&'static [(Act, &'static str)]),
    Note(&'static str),
    Scenes,
    Presets,
    File,
}

struct Text {
    s: Vec<u16>,
    rc: RECT,
    font: usize,
    color: u32,
    flags: u32,
}

struct Hit {
    rc: [f32; 4],
    act: Act,
    /// Kaydiricilar icin izin alani.
    track: [f32; 2],
}

struct Ui {
    hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u32,
    w: i32,
    h: i32,
    k: f32,
    fonts: [HFONT; 5],
    page: usize,
    scroll: f32,
    max_scroll: f32,
    mouse: (f32, f32),
    hot: Option<Act>,
    drag: Option<Hit>,
    hits: Vec<Hit>,
    texts: Vec<Text>,
    open: Option<Key>,
    hsv: [f32; 3],
    mine: Vec<(PathBuf, String, Config)>,
    tw: Vec<(Tweak, u32)>,
    msg: String,
    r: Renderer,
    tile: Vec<u32>,
    t0: Instant,
}

thread_local! {
    static UI: RefCell<Option<Box<Ui>>> = const { RefCell::new(None) };
}

fn ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(|u| f(u))))
}

fn hwnd() -> HWND {
    ui(|u| u.hwnd).unwrap_or(null_mut())
}

/// Pencere aciksa yeniden cizer.
pub fn refresh() {
    let h = hwnd();
    if !h.is_null() {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

pub fn close() {
    let h = hwnd();
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
    }
}

pub fn open(page: Option<usize>) {
    if let Some(p) = page {
        ui(|u| u.go(p));
    }
    let h = hwnd();
    unsafe {
        if !h.is_null() {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
            refresh();
            return;
        }
        let hinst = GetModuleHandleW(null());
        let class = wide(CLASS);
        let mut wc: WNDCLASSEXW = core::mem::zeroed();
        wc.cbSize = core::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        wc.hIcon = LoadIconW(hinst, 1 as _);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassExW(&wc);

        // Imlecin bulundugu monitorun calisma alanina ortala.
        let mut p: POINT = core::mem::zeroed();
        GetCursorPos(&mut p);
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = core::mem::zeroed();
        mi.cbSize = core::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let a = mi.rcWork;
        let w = ((1040.0 * dx as f32 / 96.0) as i32).min(a.right - a.left);
        let hh = ((740.0 * dx as f32 / 96.0) as i32).min(a.bottom - a.top);
        let (x, y) = ((a.left + a.right - w) / 2, (a.top + a.bottom - hh) / 2);
        let h = CreateWindowExW(0, class.as_ptr(), wide("RustTB").as_ptr(), WS_OVERLAPPEDWINDOW, x, y, w, hh, null_mut(), null_mut(), hinst, null());
        let dark = 1i32;
        DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const _ as _, 4);
        let cap = bgr(SIDE);
        DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR as u32, &cap as *const _ as _, 4);
        let mut u = Box::new(Ui {
            hwnd: h,
            dc: CreateCompatibleDC(null_mut()),
            bmp: null_mut(),
            bits: null_mut(),
            w: 0,
            h: 0,
            k: 1.0,
            fonts: [null_mut(); 5],
            page: 0,
            scroll: 0.0,
            max_scroll: 0.0,
            mouse: (-1.0, -1.0),
            hot: None,
            drag: None,
            hits: Vec::new(),
            texts: Vec::new(),
            open: None,
            hsv: [0.0; 3],
            mine: Vec::new(),
            tw: Vec::new(),
            msg: String::new(),
            r: Renderer::default(),
            tile: Vec::new(),
            t0: Instant::now(),
        });
        u.go(page.unwrap_or(0));
        u.set_dpi(GetDpiForWindow(h) as f32 / 96.0);
        UI.with(|c| *c.borrow_mut() = Some(u));
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetTimer(h, T_ANIM, 66, None);
    }
}

fn bgr(c: u32) -> u32 {
    (c & 0xFF) << 16 | (c & 0xFF00) | c >> 16
}

const OFF_ON: &[&str] = &["Kapalı", "Açık"];
const WHEN: &[&str] = &["Oynat", "Duraklat", "Gizle", "Varsayılan"];

fn rows(page: usize, c: &Config) -> Vec<Row> {
    use Row::*;
    let mut v = Vec::new();
    let kind = c.kind();
    match page {
        0 => {
            v.push(Scenes);
            if kind == Kind::Media {
                v.extend([
                    Head("Dosya"),
                    File,
                    Seg(Fit, "Yerleşim", &["Kapla", "Sığdır", "Uzat", "Döşe"]),
                    Slider(PosY, "Dikey konum", "%"),
                    Slider(Scroll, "Kayma", ""),
                    Slider(Speed, "Kayma hızı", "%"),
                ]);
            }
            if kind != Kind::None {
                v.push(Head("Renk"));
                if !matches!(kind, Kind::Media | Kind::Solid) {
                    if c.get(Scene) != 9 {
                        v.push(Color(C2, "Ana renk"));
                        v.push(Color(C3, "İkinci renk"));
                    }
                    v.push(Color(C1, "Zemin"));
                    v.push(Slider(BgAlpha, "Zemin yoğunluğu", "%"));
                } else if kind == Kind::Solid {
                    v.push(Color(C2, "Renk"));
                }
                v.extend([Slider(Opacity, "Sahne opaklığı", "%"), Slider(Bright, "Parlaklık", "%")]);
                if kind != Kind::Media {
                    v.push(Slider(HueCycle, "Renk döngüsü", "%"));
                }
            }
            if !matches!(kind, Kind::None | Kind::Media | Kind::Solid) {
                v.extend([Head("Hareket"), Slider(Speed, "Hız", "%")]);
                if kind != Kind::Audio {
                    v.push(Slider(Size, "Boyut", "%"));
                    v.push(Toggle(Reverse, "Ters yön", "Hareketi geriye oynatır"));
                }
                v.push(Slider(Density, "Yoğunluk", "%"));
            }
            if kind != Kind::None {
                v.push(Head("Etkileşim"));
                v.push(Slider(AudioReact, "Müziğe tepki", "%"));
                if render::needs_audio(c) {
                    v.push(Slider(AudioGain, "Ses hassasiyeti", "%"));
                }
            }
            v.push(Slider(MouseGlow, "Fare ışığı", "%"));
            if c.get(MouseGlow) > 0 {
                v.push(Color(MouseColor, "Işık rengi"));
                v.push(Slider(MouseSize, "Işık boyutu", "%"));
            }
        }
        1 => v.extend([
            Head("Hazır temalar"),
            Presets,
            Head("Kendi temaların"),
            Buttons(&[(Act::SaveTheme, "Bu görünümü kaydet"), (Act::Random, "Rastgele"), (Act::Import, "İçe aktar"), (Act::Export, "Dışa aktar")]),
            Note("Kendi temanı silmek için üzerine sağ tıkla."),
        ]),
        2 => {
            v.extend([Head("Cam"), Seg(Glass, "Malzeme", &["Windows", "Saydam", "Bulanık", "Akrilik", "Opak"])]);
            if c.get(Glass) == 0 {
                v.push(Note("Windows malzemesi opaktır: sahnenin görünmesi için başka bir malzeme seç."));
            } else {
                v.push(Color(GlassColor, "Cam rengi"));
                if c.get(Glass) != 4 {
                    v.push(Slider(GlassAlpha, "Renk yoğunluğu", "%"));
                }
                v.push(Toggle(HideLine, "Üst çizgiyi gizle", "Görev çubuğunun üstündeki ince çizgi"));
            }
            v.extend([
                Head("Şekil"),
                Slider(MarginX, "Yan boşluk", " px"),
                Slider(MarginTop, "Üst boşluk", " px"),
                Slider(MarginBottom, "Alt boşluk", " px"),
                Slider(Radius, "Köşe yuvarlaklığı", " px"),
                Head("Kenarlık"),
                Slider(Border, "Kalınlık", " px"),
            ]);
            if c.get(Border) > 0 {
                v.push(Toggle(BorderFlow, "Akan kenarlık", "Sahnenin iki rengi kenarda dolaşır"));
                if !c.on(BorderFlow) {
                    v.push(Color(BorderColor, "Kenarlık rengi"));
                }
                v.push(Slider(BorderAlpha, "Kenarlık opaklığı", "%"));
            }
        }
        3 => {
            v.extend([
                Head("Simgeler"),
                Slider(IconSize, "Boyut", " px"),
                Slider(IconGap, "Aralık", " px"),
                Slider(IconOpacity, "Opaklık", "%"),
                Head("Düğmeler"),
                Slider(BtnRadius, "Köşe yuvarlaklığı", " px"),
                Toggle(BtnFill, "Düğme zemini", "Her simgenin arkasına renkli zemin koyar"),
            ]);
            if c.on(BtnFill) {
                v.extend([Color(BtnColor, "Zemin rengi"), Slider(BtnAlpha, "Zemin opaklığı", "%")]);
            }
            v.push(Toggle(SearchClear, "Saydam arama kutusu", "Kutunun zeminini saydam, yazısını açık renk yapar"));
            v.extend([Head("Çalışan uygulama göstergesi"), Toggle(IndOn, "Özel gösterge", "Simgenin altındaki çizgi")]);
            if c.on(IndOn) {
                v.extend([
                    Color(IndColor, "Renk"),
                    Slider(IndWidth, "Genişlik", " px"),
                    Slider(IndHeight, "Kalınlık", " px"),
                ]);
            }
        }
        4 => {
            v.extend([Head("Yazılar"), Toggle(TextOn, "Özel yazı rengi", "Saat, tarih ve sistem simgeleri")]);
            if c.on(TextOn) {
                v.push(Color(TextColor, "Yazı rengi"));
            }
            v.extend([
                Slider(ClockSize, "Saat yazı boyutu", " px"),
                Seg(ClockFont, "Yazı tipi", &["Windows", "Segoe", "Consolas", "Bahnschrift", "Georgia", "Comic"]),
                Toggle(ClockBold, "Kalın yazı", ""),
                Head("Gizle"),
                Toggle(HideDate, "Tarih", "Yalnızca saat kalır"),
                Toggle(HideChevron, "Gizli simgeler oku", "Taşan tepsi simgelerini açan ok"),
                Toggle(HideTray, "Tepsi simgeleri", "RustTB simgesi de gizlenir; ayarlar için exe'yi yeniden çalıştır"),
                Toggle(HideQuick, "Ağ, ses, pil", "Win+A yine çalışır"),
                Toggle(HideClock, "Saat ve bildirimler", "Win+N yine çalışır"),
            ]);
        }
        _ => v.extend([
            Head("Sahne ne zaman oynasın?"),
            Seg(OnMax, "Pencere ekranı kaplayınca", WHEN),
            Seg(OnBattery, "Pildeyken", WHEN),
            Slider(Fps, "Kare hızı", " fps"),
            Note("“Varsayılan”, Windows'un kendi görünümüne döner. Tam ekran oyun ve videolarda sahne her zaman durur."),
            Head("Windows ayarları"),
            Tweak(tweaks::Tweak::Startup, "Windows ile başlat", OFF_ON),
            Tweak(tweaks::Tweak::Alignment, "Hizalama", &["Sol", "Orta"]),
            Tweak(tweaks::Tweak::Search, "Arama", &["Gizli", "Simge", "Kutu", "Simge ve etiket"]),
            Tweak(tweaks::Tweak::Combine, "Düğmeleri birleştir", &["Her zaman", "Dolunca", "Asla"]),
            Tweak(tweaks::Tweak::TaskView, "Görev görünümü", OFF_ON),
            Tweak(tweaks::Tweak::Widgets, "Pencere öğeleri", OFF_ON),
            Tweak(tweaks::Tweak::ClockSeconds, "Saatte saniye", OFF_ON),
            Tweak(tweaks::Tweak::ShowDesktop, "Masaüstünü göster köşesi", OFF_ON),
            Tweak(tweaks::Tweak::AutoHide, "Otomatik gizle", OFF_ON),
            Head("Bakım"),
            Buttons(&[(Act::Reset, "Görünümü sıfırla"), (Act::RestartExplorer, "Explorer'ı yeniden başlat")]),
        ]),
    }
    v
}

/// Onizlemeler icin yapay muzik spektrumu.
fn fake_audio(t: f32) -> [f32; BANDS] {
    core::array::from_fn(|i| {
        let x = i as f32;
        (0.85 - x / 70.0) * (0.5 + 0.3 * (t * 5.0 + x * 0.9).sin() + 0.2 * (t * 8.3 - x * 1.7).sin()).max(0.05)
    })
}

impl Ui {
    fn go(&mut self, p: usize) {
        self.page = p.min(PAGES.len() - 1);
        self.scroll = 0.0;
        self.open = None;
        self.msg.clear();
        self.mine.clear();
        self.tw.clear();
        if self.page == 1 {
            self.load_mine();
        }
        if self.page == 5 {
            use Tweak::*;
            self.tw = [Startup, Alignment, Search, Combine, TaskView, Widgets, ClockSeconds, ShowDesktop, AutoHide]
                .map(|t| (t, tweaks::get(t)))
                .to_vec();
        }
    }

    fn load_mine(&mut self) {
        self.mine = std::fs::read_dir(themes_dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "rusttb"))
            .filter_map(|p| {
                let c = Config::parse(&std::fs::read_to_string(&p).ok()?);
                let n = p.file_stem()?.to_string_lossy().into_owned();
                Some((p, n, c))
            })
            .take(60)
            .collect();
        self.mine.sort_by_key(|m| (m.1.len(), m.1.clone()));
    }

    unsafe fn set_dpi(&mut self, k: f32) {
        self.k = k;
        let make = |px: f32, weight: i32, face: &str| {
            CreateFontW(-(px * k).round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, wide(face).as_ptr())
        };
        for f in self.fonts {
            DeleteObject(f);
        }
        self.fonts = [
            make(14.0, 400, "Segoe UI Variable Text"),
            make(12.0, 400, "Segoe UI Variable Small"),
            make(14.0, 600, "Segoe UI Variable Text"),
            make(24.0, 600, "Segoe UI Variable Display"),
            make(16.0, 400, "Segoe Fluent Icons"),
        ];
    }

    fn sel(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (mx, my) = self.mouse;
        mx >= x && mx < x + w && my >= y && my < y + h
    }

    fn in_content(&self) -> bool {
        self.mouse.1 >= HEAD_H
    }

    fn cv(&mut self) -> Canvas<'_> {
        let (w, h) = (self.w as usize, self.h as usize);
        // SAFETY: `bits`, w*h pikselli DIB'i gosterir ve `resize` ile birlikte degisir.
        Canvas { buf: unsafe { core::slice::from_raw_parts_mut(self.bits, w * h) }, stride: w, x0: 0, y0: 0, w, h }
    }

    /// Dolu yuvarlak dikdortgen. Ic kisim dogrudan yazilir, yalnizca koseler yumusatilir.
    fn rr(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        let k = self.k;
        let (x, y, w, h, r) = ((x * k).round(), (y * k).round(), (w * k).round(), (h * k).round(), r * k);
        let c = rgb(color);
        let mut cv = self.cv();
        let edge = r.ceil() as i32 + 1;
        for py in (y as i32).max(0)..((y + h) as i32).min(cv.h as i32) {
            let ry = py - y as i32;
            let corner = r > 0.0 && (ry < edge || ry >= h as i32 - edge);
            let (x0, x1) = ((x as i32).max(0), ((x + w) as i32).min(cv.w as i32));
            if x0 >= x1 {
                return;
            }
            if !corner {
                cv.row(py as usize)[x0 as usize..x1 as usize].fill(0xFF00_0000 | color);
                continue;
            }
            for px in x0..x1 {
                let rx = px - x as i32;
                if rx >= edge && rx < w as i32 - edge {
                    cv.row(py as usize)[px as usize] = 0xFF00_0000 | color;
                } else {
                    let d = sd_round(rx as f32 + 0.5, ry as f32 + 0.5, w, h, r);
                    cv.blend(px, py, c, (0.5 - d).clamp(0.0, 1.0));
                }
            }
        }
    }

    fn ring(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, b: f32, color: u32) {
        let k = self.k;
        self.cv().round_rect((x * k).round(), (y * k).round(), (w * k).round(), (h * k).round(), r * k, b * k, rgb(color), 1.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, font: usize, color: u32, align: u32) {
        let k = self.k;
        let rc = RECT { left: (x * k) as i32, top: (y * k) as i32, right: ((x + w) * k) as i32, bottom: ((y + h) * k) as i32 };
        self.texts.push(Text { s: wide(s), rc, font, color, flags: align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS });
    }

    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, act: Act) {
        self.hits.push(Hit { rc: [x, y, w, h], act, track: [x, w] });
    }

    /// Sahne onizlemesi.
    #[allow(clippy::too_many_arguments)]
    fn preview(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: &Config, dpi: f32) {
        let k = self.k;
        let (px, py) = ((x * k).round() as i32, (y * k).round() as i32);
        let (pw, ph) = ((w * k).round() as usize, (h * k).round() as usize);
        if py >= self.h || py + ph as i32 <= 0 {
            return;
        }
        let t = self.t0.elapsed().as_secs_f32();
        let mut buf = core::mem::take(&mut self.tile);
        buf.resize(pw * ph, 0);
        let audio = fake_audio(t);
        let inp = Input { t: 4.0 + t * c.get(Speed) as f32 / 50.0, dpi, audio: &audio, mouse: None, frame: None };
        self.r.render(&mut buf[..pw * ph], pw, ph, c, &inp);
        // Arkaya duvar kagidi yerine yumusak bir gecis konur.
        let (a, b): (Rgb, Rgb) = (rgb(0x2B3A67), rgb(0x7A4E6D));
        let mut cv = self.cv();
        for yy in 0..ph {
            let sy = py + yy as i32;
            if sy < 0 || sy >= cv.h as i32 {
                continue;
            }
            for xx in 0..pw {
                let m = (xx as f32 / pw as f32 + yy as f32 / ph as f32 * 0.2).min(1.0);
                let base = 0xFF00_0000 | to_u32(rusttb_engine::canvas::mix(a, b, m));
                let d = sd_round(xx as f32 + 0.5, yy as f32 + 0.5, pw as f32, ph as f32, r * k);
                let v = rusttb_engine::canvas::over(base, buf[yy * pw + xx]);
                let sx = px + xx as i32;
                if d < -0.5 {
                    if sx >= 0 && (sx as usize) < cv.w {
                        cv.row(sy as usize)[sx as usize] = v;
                    }
                } else {
                    cv.blend(sx, sy, rgb(v), (0.5 - d).clamp(0.0, 1.0));
                }
            }
        }
        self.tile = buf;
    }

    #[allow(clippy::too_many_arguments)]
    fn tile(&mut self, x: f32, y: f32, w: f32, name: &str, c: &Config, on: bool, act: Act) {
        let h = 82.0;
        let hot = self.in_content() && self.sel(x, y, w, h);
        self.rr(x, y, w, h, 10.0, if hot { CARD_HOT } else { CARD });
        if act == Act::Scene(99) {
            self.rr(x + 6.0, y + 6.0, w - 12.0, 44.0, 7.0, 0x2A3142);
            self.text("\u{E91B}   \u{E714}", x, y + 6.0, w, 44.0, 4, MUTED, DT_CENTER);
        } else {
            self.preview(x + 6.0, y + 6.0, w - 12.0, 44.0, 7.0, c, self.k * 0.9);
        }
        if on {
            self.ring(x, y, w, h, 10.0, 2.0, ACCENT);
        }
        self.text(name, x + 12.0, y + 52.0, w - 24.0, 28.0, if on { 2 } else { 0 }, if on { TEXT } else { 0xD5DAE3 }, DT_LEFT);
        self.hit(x, y, w, h, act);
    }

    fn seg(&mut self, x: f32, y: f32, w: f32, opts: &[&str], cur: usize, act: impl Fn(usize) -> Act) {
        let n = opts.len() as f32;
        self.rr(x, y, w, 32.0, 8.0, SIDE);
        let sw = w / n;
        for (i, o) in opts.iter().enumerate() {
            let sx = x + i as f32 * sw;
            let on = i == cur;
            if on {
                self.rr(sx + 2.0, y + 2.0, sw - 4.0, 28.0, 6.0, ACCENT);
            } else if self.in_content() && self.sel(sx, y, sw, 32.0) {
                self.rr(sx + 2.0, y + 2.0, sw - 4.0, 28.0, 6.0, CARD_HOT);
            }
            self.text(o, sx + 3.0, y, sw - 6.0, 32.0, 1, if on { 0x06251B } else { TEXT }, DT_CENTER);
            self.hit(sx, y, sw, 32.0, act(i));
        }
    }

    fn slider_bar(&mut self, x: f32, y: f32, w: f32, f: f32, act: Act) {
        let hot = self.drag.as_ref().is_some_and(|d| d.act == act) || (self.in_content() && self.sel(x - 8.0, y - 14.0, w + 16.0, 28.0));
        self.rr(x, y - 2.0, w, 4.0, 2.0, TRACK);
        self.rr(x, y - 2.0, (w * f).max(4.0), 4.0, 2.0, ACCENT);
        let r = if hot { 8.0 } else { 7.0 };
        self.rr(x + w * f - r, y - r, r * 2.0, r * 2.0, r, TEXT);
        self.hits.push(Hit { rc: [x - 8.0, y - 14.0, w + 16.0, 28.0], act, track: [x, w] });
    }

    fn row(&mut self, x: f32, y: f32, w: f32, row: &Row, c: &Config) -> f32 {
        let ctl = 330f32.min(w * 0.5);
        let cx = x + w - ctl - 16.0;
        let label_w = w - ctl - 48.0;
        match row {
            Row::Head(s) => {
                self.text(s, x, y + 10.0, w, 30.0, 2, TEXT, DT_LEFT);
                42.0
            }
            Row::Note(s) => {
                self.text(s, x, y, w, 26.0, 1, MUTED, DT_LEFT);
                30.0
            }
            Row::Slider(k, name, unit) => {
                self.rr(x, y, w, 46.0, 8.0, CARD);
                self.text(name, x + 16.0, y, label_w, 46.0, 0, TEXT, DT_LEFT);
                let (a, b) = k.range();
                let v = c.get(*k);
                self.slider_bar(cx, y + 23.0, ctl - 74.0, (v - a) as f32 / (b - a) as f32, Act::Slider(*k));
                let s = if *unit == "%" { format!("%{v}") } else { format!("{v}{unit}") };
                self.text(&s, x + w - 78.0, y, 62.0, 46.0, 0, MUTED, DT_RIGHT);
                50.0
            }
            Row::Toggle(k, name, desc) => {
                let hot = self.in_content() && self.sel(x, y, w, 46.0);
                self.rr(x, y, w, 46.0, 8.0, if hot { CARD_HOT } else { CARD });
                if desc.is_empty() {
                    self.text(name, x + 16.0, y, w - 90.0, 46.0, 0, TEXT, DT_LEFT);
                } else {
                    self.text(name, x + 16.0, y + 4.0, w - 90.0, 21.0, 0, TEXT, DT_LEFT);
                    self.text(desc, x + 16.0, y + 23.0, w - 90.0, 18.0, 1, MUTED, DT_LEFT);
                }
                self.switch(x + w - 58.0, y + 12.0, c.on(*k));
                self.hit(x, y, w, 46.0, Act::Toggle(*k));
                50.0
            }
            Row::Seg(k, name, opts) => {
                self.rr(x, y, w, 46.0, 8.0, CARD);
                let sw = (opts.len() as f32 * 92.0).clamp(ctl, w * 0.68);
                self.text(name, x + 16.0, y, w - sw - 40.0, 46.0, 0, TEXT, DT_LEFT);
                let k = *k;
                self.seg(x + w - sw - 12.0, y + 7.0, sw, opts, c.get(k) as usize, |i| Act::Choose(k, i as i32));
                50.0
            }
            Row::Tweak(t, name, opts) => {
                self.rr(x, y, w, 46.0, 8.0, CARD);
                let sw = (opts.len() as f32 * 92.0).min(w * 0.6);
                self.text(name, x + 16.0, y, w - sw - 40.0, 46.0, 0, TEXT, DT_LEFT);
                let cur = self.tw.iter().find(|x| x.0 == *t).map_or(0, |x| x.1) as usize;
                let t = *t;
                self.seg(x + w - sw - 12.0, y + 7.0, sw, opts, cur, |i| Act::Tweak(t, i as u32));
                50.0
            }
            Row::Color(k, name) => {
                let open = self.open == Some(*k);
                let h = if open { 176.0 } else { 46.0 };
                self.rr(x, y, w, h, 8.0, CARD);
                self.text(name, x + 16.0, y, w - 200.0, 46.0, 0, TEXT, DT_LEFT);
                self.text(&format!("#{:06X}", c.color(*k)), x + w - 170.0, y, 90.0, 46.0, 0, MUTED, DT_RIGHT);
                self.rr(x + w - 68.0, y + 10.0, 52.0, 26.0, 7.0, c.color(*k));
                self.ring(x + w - 68.0, y + 10.0, 52.0, 26.0, 7.0, 1.0, 0x596275);
                self.hit(x, y, w, 46.0, Act::Pick(*k));
                if open {
                    self.picker(x + 16.0, y + 50.0, w - 32.0, *k);
                }
                h + 4.0
            }
            Row::Buttons(b) => {
                let bw = ((w - 8.0 * (b.len() - 1) as f32) / b.len() as f32).min(210.0);
                for (i, (act, name)) in b.iter().enumerate() {
                    let bx = x + i as f32 * (bw + 8.0);
                    let hot = self.in_content() && self.sel(bx, y, bw, 38.0);
                    self.rr(bx, y, bw, 38.0, 8.0, if hot { 0x323849 } else { CARD_HOT });
                    self.text(name, bx + 6.0, y, bw - 12.0, 38.0, 0, TEXT, DT_CENTER);
                    self.hit(bx, y, bw, 38.0, act.clone());
                }
                48.0
            }
            Row::File => {
                self.rr(x, y, w, 58.0, 8.0, CARD);
                let (l1, l2, col) = match (c.file.rsplit(['\\', '/']).next().unwrap_or(""), overlay::error()) {
                    (_, e) if !e.is_empty() => (e, c.file.clone(), WARN),
                    (n, _) => (n.to_string(), "JPG, PNG, WebP, GIF, MP4, WMV, MKV…".to_string(), TEXT),
                };
                self.text(&l1, x + 16.0, y + 8.0, w - 170.0, 22.0, 0, col, DT_LEFT);
                self.text(&l2, x + 16.0, y + 29.0, w - 170.0, 20.0, 1, MUTED, DT_LEFT);
                let hot = self.in_content() && self.sel(x + w - 136.0, y + 11.0, 120.0, 36.0);
                self.rr(x + w - 136.0, y + 11.0, 120.0, 36.0, 8.0, if hot { 0x4CF0BD } else { ACCENT });
                self.text("Dosya seç", x + w - 136.0, y + 11.0, 120.0, 36.0, 2, 0x06251B, DT_CENTER);
                self.hit(x + w - 136.0, y + 11.0, 120.0, 36.0, Act::Browse);
                62.0
            }
            Row::Scenes => {
                let mut items = Vec::new();
                for (id, name, _) in SCENES {
                    let mut p = Config::default();
                    for k in [C1, C2, C3] {
                        p.set(k, c.get(k));
                    }
                    p.set(Scene, *id);
                    p.set(Speed, 50);
                    items.push((name.to_string(), p, c.get(Scene) == *id, Act::Scene(*id)));
                }
                self.grid(x, y, w, items)
            }
            Row::Presets => {
                let same = |p: &Config| Key::ALL.iter().all(|k| k.is_general() || p.get(*k) == c.get(*k));
                let items = PRESETS
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let pc = p.config();
                        let on = same(&pc);
                        (p.name.to_string(), pc, on, Act::Preset(i))
                    })
                    .collect();
                self.grid(x, y, w, items)
            }
        }
    }

    fn grid(&mut self, x: f32, y: f32, w: f32, items: Vec<(String, Config, bool, Act)>) -> f32 {
        let cols = (w / 180.0).floor().max(2.0);
        let tw = (w - (cols - 1.0) * 8.0) / cols;
        let n = items.len();
        for (i, (name, mut c, on, act)) in items.into_iter().enumerate() {
            // Kucuk kutuda gercek yan bosluk sigmaz.
            c.set(MarginX, c.get(MarginX).min(8));
            let (cx, cy) = ((i as f32 % cols), (i as f32 / cols).floor());
            self.tile(x + cx * (tw + 8.0), y + cy * 90.0, tw, &name, &c, on, act);
        }
        (n as f32 / cols).ceil() * 90.0 + 4.0
    }

    fn switch(&mut self, x: f32, y: f32, on: bool) {
        self.rr(x, y, 42.0, 22.0, 11.0, if on { ACCENT } else { TRACK });
        self.rr(if on { x + 23.0 } else { x + 3.0 }, y + 3.0, 16.0, 16.0, 8.0, if on { 0x06251B } else { TEXT });
    }

    fn picker(&mut self, x: f32, y: f32, w: f32, k: Key) {
        let [h, s, v] = self.hsv;
        for i in 0..3 {
            let by = y + i as f32 * 28.0;
            let ks = self.k;
            let (px, py, pw, ph) = (((x) * ks) as i32, ((by + 4.0) * ks) as i32, (w * ks) as i32, (14.0 * ks) as i32);
            let mut cv = self.cv();
            for yy in py.max(0)..(py + ph).min(cv.h as i32) {
                for xx in 0..pw {
                    let f = xx as f32 / pw as f32;
                    let c = match i {
                        0 => hsv(f, 1.0, 1.0),
                        1 => hsv(h, f, v.max(0.25)),
                        _ => hsv(h, s, f),
                    };
                    let d = sd_round(xx as f32 + 0.5, (yy - py) as f32 + 0.5, pw as f32, ph as f32, ph as f32 / 2.0);
                    cv.blend(px + xx, yy, c, (0.5 - d).clamp(0.0, 1.0));
                }
            }
            let f = self.hsv[i];
            self.rr(x + w * f - 9.0, by + 2.0, 18.0, 18.0, 9.0, 0xFFFFFF);
            self.rr(x + w * f - 6.0, by + 5.0, 12.0, 12.0, 6.0, to_u32(hsv(h, if i == 0 { 1.0 } else { s }, if i == 0 { 1.0 } else { v })));
            self.hits.push(Hit { rc: [x - 8.0, by, w + 16.0, 26.0], act: Act::Hsv(k, i), track: [x, w] });
        }
        const SW: [u32; 14] = [
            0xFFFFFF, 0x000000, 0x0B1026, 0xFF3B30, 0xFF7A00, 0xFFC145, 0x34C759, 0x22E6A8, 0x00C8FF, 0x0A84FF, 0x7B5CFF, 0xBF5AF2,
            0xFF2BD6, 0x8E8E93,
        ];
        let cell = (w / SW.len() as f32).min(46.0);
        for (i, c) in SW.iter().enumerate() {
            let sx = x + i as f32 * cell;
            self.rr(sx, y + 88.0, cell - 6.0, 26.0, 7.0, *c);
            self.ring(sx, y + 88.0, cell - 6.0, 26.0, 7.0, 1.0, 0x596275);
            self.hit(sx, y + 88.0, cell - 6.0, 26.0, Act::Swatch(k, *c));
        }
    }

    fn sidebar(&mut self, h: f32, c: &Config) {
        self.rr(0.0, 0.0, SIDE_W, h, 0.0, SIDE);
        self.rr(20.0, 22.0, 32.0, 32.0, 9.0, ACCENT);
        self.rr(26.0, 40.0, 20.0, 7.0, 3.0, 0x06251B);
        self.text("RustTB", 62.0, 18.0, 140.0, 24.0, 2, TEXT, DT_LEFT);
        self.text("Görev çubuğu sahneleri", 62.0, 38.0, 150.0, 18.0, 1, MUTED, DT_LEFT);
        for (i, (name, icon)) in PAGES.iter().enumerate() {
            let y = 80.0 + i as f32 * 44.0;
            let on = i == self.page;
            if on || self.sel(10.0, y, SIDE_W - 20.0, 40.0) {
                self.rr(10.0, y, SIDE_W - 20.0, 40.0, 8.0, if on { CARD_HOT } else { CARD });
            }
            if on {
                self.rr(10.0, y + 11.0, 3.0, 18.0, 1.5, ACCENT);
            }
            let g = String::from_utf16_lossy(&[*icon]);
            self.text(&g, 24.0, y, 24.0, 40.0, 4, if on { ACCENT } else { MUTED }, DT_LEFT);
            self.text(name, 56.0, y, 140.0, 40.0, if on { 2 } else { 0 }, if on { TEXT } else { 0xC9D0DC }, DT_LEFT);
        }
        let y = h - 122.0;
        self.rr(10.0, y, SIDE_W - 20.0, 112.0, 10.0, CARD);
        self.text("Etkin", 24.0, y + 10.0, 100.0, 24.0, 2, TEXT, DT_LEFT);
        self.switch(SIDE_W - 66.0, y + 11.0, c.on(Enabled));
        let (col, a, b) = match link() {
            _ if !c.on(Enabled) => (MUTED, "Kapalı".to_string(), "Windows görünümü etkin".to_string()),
            Link::Waiting => (WARN, "Bağlanıyor…".into(), "Explorer bekleniyor".into()),
            Link::Failed(hr) => (0xFF6B6B, "Bağlanamadı".into(), format!("Hata {hr:08X}")),
            Link::Ok(0, _) if c.get(Glass) != 0 => (WARN, "Öğe bulunamadı".into(), "Windows sürümü farklı".into()),
            Link::Ok(m, ok) if ok < m => (WARN, "Kısmen uygulandı".into(), format!("{ok}/{m} ayar")),
            Link::Ok(_, ok) => (ACCENT, "Çalışıyor".into(), format!("{ok} ayar uygulandı")),
        };
        self.rr(24.0, y + 49.0, 8.0, 8.0, 4.0, col);
        self.text(&a, 40.0, y + 42.0, 150.0, 22.0, 0, TEXT, DT_LEFT);
        self.text(&b, 24.0, y + 62.0, 170.0, 18.0, 1, MUTED, DT_LEFT);
        let fps = overlay::FPS.load(std::sync::atomic::Ordering::Relaxed);
        let mem = util::memory_mb().1;
        self.text(&format!("{fps} fps · {mem:.0} MB (ayarlar açık)"), 24.0, y + 82.0, 170.0, 18.0, 1, MUTED, DT_LEFT);
    }

    unsafe fn paint(&mut self, c: &Config) {
        if self.bmp.is_null() {
            return;
        }
        let k = self.k;
        let (w, h) = (self.w as f32 / k, self.h as f32 / k);
        self.hits.clear();
        self.texts.clear();
        GdiFlush();
        self.rr(SIDE_W, 0.0, w - SIDE_W, h, 0.0, BG);

        // Icerik
        let pad = 28.0;
        let (x, cw) = (SIDE_W + pad, w - SIDE_W - 2.0 * pad);
        let mut y = HEAD_H + 6.0 - self.scroll;
        let top = y;
        for r in rows(self.page, c) {
            y += self.row(x, y, cw, &r, c);
        }
        if self.page == 1 {
            let items = self.mine.iter().map(|(p, n, c)| (n.clone(), c.clone(), false, Act::Mine(p.clone()))).collect();
            y += self.grid(x, y, cw, items);
        }
        self.max_scroll = (y - top + HEAD_H + 26.0 - h).max(0.0);
        if self.max_scroll > 0.0 {
            let view = h - HEAD_H;
            let len = (view * view / (view + self.max_scroll)).max(30.0);
            let sy = HEAD_H + (view - len) * (self.scroll / self.max_scroll);
            self.rr(w - 9.0, sy, 4.0, len, 2.0, TRACK);
        }
        // Baslik icerigin ustunu orter; icerik tiklamalari basliga tasmasin.
        let clip_n = self.texts.len();
        self.hits.retain_mut(|hh| {
            let cut = (HEAD_H - hh.rc[1]).max(0.0);
            hh.rc[1] += cut;
            hh.rc[3] -= cut;
            hh.rc[3] > 0.0
        });
        self.rr(SIDE_W, 0.0, w - SIDE_W, HEAD_H, 0.0, BG);
        self.text(PAGES[self.page].0, x, 14.0, cw * 0.4, 40.0, 3, TEXT, DT_LEFT);
        let m = core::mem::take(&mut self.msg);
        self.text(&m, x + cw * 0.4, 14.0, cw * 0.6, 40.0, 1, WARN, DT_RIGHT);
        self.msg = m;
        self.live(x, 62.0, cw, 56.0, c);
        self.sidebar(h, c);
        // Kenar cubugu tiklamalari
        for i in 0..PAGES.len() {
            self.hit(10.0, 80.0 + i as f32 * 44.0, SIDE_W - 20.0, 40.0, Act::Page(i));
        }
        self.hit(10.0, h - 122.0, SIDE_W - 20.0, 36.0, Act::Toggle(Enabled));

        // Yazilar
        SetBkMode(self.dc, TRANSPARENT as i32);
        for (n, t) in self.texts.iter_mut().enumerate() {
            if n == 0 || (n == clip_n && clip_n > 0) {
                SelectClipRgn(self.dc, null_mut());
                if n < clip_n {
                    IntersectClipRect(self.dc, (SIDE_W * k) as i32, (HEAD_H * k) as i32, self.w, self.h);
                }
            }
            SelectObject(self.dc, self.fonts[t.font]);
            SetTextColor(self.dc, bgr(t.color));
            DrawTextW(self.dc, t.s.as_ptr(), t.s.len() as i32 - 1, &mut t.rc, t.flags);
        }
        SelectClipRgn(self.dc, null_mut());
        GdiFlush();
    }

    /// Ustteki canli onizleme: gercek cubugun kucuk bir taklidi.
    fn live(&mut self, x: f32, y: f32, w: f32, h: f32, c: &Config) {
        if c.kind() == Kind::Media {
            self.rr(x, y, w, h, 10.0, 0x2A3142);
            self.text("Resim ve video doğrudan görev çubuğunda oynar", x, y, w, h, 1, MUTED, DT_CENTER);
            return;
        }
        let mut p = c.clone();
        p.set(MarginX, c.get(MarginX) / 2);
        self.preview(x, y, w, h, 10.0, &p, self.k * h / 48.0);
        // Simge taklitleri
        let s = c.get(IconSize) as f32;
        let gap = 20.0 + c.get(IconGap) as f32;
        let n = 6;
        let mut ix = x + w / 2.0 - (n as f32 * (s + gap) - gap) / 2.0;
        let iy = y + (h - s) / 2.0;
        for (i, col) in [0x4CC2FF, 0xFFC83D, 0x38D6C4, 0xFF7E6B, 0xB69CFF, 0x7BE07B].into_iter().enumerate() {
            if c.on(BtnFill) {
                let k = self.k;
                let (bx, by, bs) = ((ix - 7.0) * k, (iy - 7.0) * k, (s + 14.0) * k);
                self.cv().round_rect(bx, by, bs, bs, c.get(BtnRadius) as f32 * k, 0.0, rgb(c.color(BtnColor)), c.pct(BtnAlpha));
            }
            self.rr(ix, iy, s, s, 6.0, col);
            if i < 2 && c.on(IndOn) {
                let (iw, ih) = (c.get(IndWidth) as f32, c.get(IndHeight) as f32);
                self.rr(ix + (s - iw) / 2.0, y + h - 3.0 - ih, iw, ih, ih / 2.0, c.color(IndColor));
            }
            ix += s + gap;
        }
        if !c.on(HideClock) {
            let col = if c.on(TextOn) { c.color(TextColor) } else { 0xFFFFFF };
            self.text("12:34", x + w - 110.0 - c.get(MarginX) as f32 / 2.0, y, 94.0, h, 2, col, DT_RIGHT);
        }
    }

    unsafe fn resize(&mut self, w: i32, h: i32) {
        if (w, h) == (self.w, self.h) || w <= 0 || h <= 0 {
            return;
        }
        let mut bi: BITMAPINFO = core::mem::zeroed();
        bi.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut p = null_mut();
        let b = CreateDIBSection(self.dc, &bi, DIB_RGB_COLORS, &mut p, null_mut(), 0);
        if b.is_null() {
            return;
        }
        SelectObject(self.dc, b);
        DeleteObject(self.bmp);
        (self.bmp, self.bits, self.w, self.h) = (b, p as *mut u32, w, h);
    }

    fn find(&self, x: f32, y: f32) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| x >= h.rc[0] && x < h.rc[0] + h.rc[2] && y >= h.rc[1] && y < h.rc[1] + h.rc[3])
    }

    /// Kaydirici konumundan deger; (ayar, yeni deger).
    fn drag_value(&mut self) -> Option<(Key, i32)> {
        let d = self.drag.as_ref()?;
        let f = ((self.mouse.0 - d.track[0]) / d.track[1]).clamp(0.0, 1.0);
        match d.act {
            Act::Slider(k) => {
                let (a, b) = k.range();
                Some((k, a + (f * (b - a) as f32).round() as i32))
            }
            Act::Hsv(k, i) => {
                self.hsv[i] = if i == 0 { f.min(0.999) } else { f };
                let [h, s, v] = self.hsv;
                Some((k, to_u32(hsv(h, s, v)) as i32))
            }
            _ => None,
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
            for f in self.fonts {
                DeleteObject(f);
            }
        }
    }
}

fn to_hsv(c: u32) -> [f32; 3] {
    let [r, g, b] = rgb(c);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let e = mx - mn;
    let h = if e < 1e-5 {
        0.0
    } else if mx == r {
        ((g - b) / e).rem_euclid(6.0)
    } else if mx == g {
        2.0 + (b - r) / e
    } else {
        4.0 + (r - g) / e
    };
    [h / 6.0, if mx > 0.0 { e / mx } else { 0.0 }, mx]
}

fn themes_dir() -> PathBuf {
    let d = data_dir().join("temalar");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn say(s: impl Into<String>) {
    let s = s.into();
    ui(|u| u.msg = s);
}

/// Dosya ac/kaydet penceresi.
fn dialog(save: bool, filter: &str, ext: &str) -> Option<String> {
    let f: Vec<u16> = filter.encode_utf16().map(|c| if c == b'|' as u16 { 0 } else { c }).chain([0, 0]).collect();
    let mut buf = vec![0u16; 2048];
    let ext = wide(ext);
    unsafe {
        let mut o: OPENFILENAMEW = core::mem::zeroed();
        o.lStructSize = core::mem::size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = hwnd();
        o.lpstrFilter = f.as_ptr();
        o.lpstrFile = buf.as_mut_ptr();
        o.nMaxFile = buf.len() as u32;
        o.lpstrDefExt = ext.as_ptr();
        o.Flags = OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        let ok = if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) };
        (ok != 0).then(|| from_wide(&buf))
    }
}

const THEME_FILTER: &str = "RustTB teması (*.rusttb)|*.rusttb|Tümü|*.*";
const MEDIA_FILTER: &str = "Resim, GIF, video|*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.tif;*.tiff;*.ico;*.heic;*.gif;*.mp4;*.m4v;*.mov;*.wmv;*.avi;*.mkv;*.webm;*.mpg|Tümü|*.*";

fn browse() {
    if let Some(f) = dialog(false, MEDIA_FILTER, "") {
        change(|c| {
            c.file = f;
            c.set(Scene, 99);
        });
    }
}

fn confirm(q: &str) -> bool {
    util::message_box(hwnd(), q, "RustTB", MB_YESNO | MB_ICONQUESTION) == IDYES
}

/// Tiklama islemleri. Pencere durumu odunc alinmamisken cagrilir
/// (dosya pencereleri ic ice ileti dongusu calistirir).
fn perform(a: Act) {
    say("");
    match a {
        Act::Page(p) => {
            ui(|u| u.go(p));
        }
        Act::Scene(99) if cfg().file.is_empty() => browse(),
        Act::Scene(s) => change(|c| {
            c.set(Scene, s);
            // Windows malzemesi opaktir; sahne arkasinda gorunmezdi.
            if s != 0 && matches!(c.get(Glass), 0 | 4) {
                c.set(Glass, 1);
            }
        }),
        Act::Preset(i) => change(|c| c.apply_look(&PRESETS[i].config())),
        Act::Mine(p) => match std::fs::read_to_string(&p) {
            Ok(t) => change(|c| c.apply_look(&Config::parse(&t))),
            Err(_) => say("Tema okunamadı"),
        },
        Act::Toggle(k) => change(|c| c.set(k, !c.on(k) as i32)),
        Act::Choose(k, v) => change(|c| c.set(k, v)),
        Act::Swatch(k, v) => {
            change(|c| c.set(k, v as i32));
            ui(|u| u.hsv = to_hsv(v));
        }
        Act::Pick(k) => {
            let v = cfg().color(k);
            ui(|u| {
                u.open = if u.open == Some(k) { None } else { Some(k) };
                u.hsv = to_hsv(v);
            });
        }
        Act::Tweak(t, v) => {
            let r = tweaks::set(t, v);
            let now = tweaks::get(t);
            ui(|u| u.tw.iter_mut().filter(|x| x.0 == t).for_each(|x| x.1 = now));
            match r {
                Err(5) => say("Windows bu ayarın değiştirilmesine izin vermiyor"),
                Err(e) => say(format!("Ayar yazılamadı (hata {e})")),
                Ok(()) => {}
            }
        }
        Act::Browse => browse(),
        Act::SaveTheme => {
            let d = themes_dir();
            let n = (1..).find(|n| !d.join(format!("Tema {n}.rusttb")).exists()).unwrap_or(1);
            match std::fs::write(d.join(format!("Tema {n}.rusttb")), cfg().to_text()) {
                Ok(()) => say(format!("“Tema {n}” kaydedildi")),
                Err(_) => say("Tema kaydedilemedi"),
            }
            ui(|u| u.load_mine());
        }
        Act::Import => {
            if let Some(f) = dialog(false, THEME_FILTER, "rusttb") {
                match std::fs::read_to_string(&f) {
                    Ok(t) if t.contains("scene=") => change(|c| c.apply_look(&Config::parse(&t))),
                    _ => say("Bu dosya bir RustTB teması değil"),
                }
            }
        }
        Act::Export => {
            if let Some(f) = dialog(true, THEME_FILTER, "rusttb") {
                say(if std::fs::write(f, cfg().to_text()).is_ok() { "Tema dışa aktarıldı" } else { "Dosya yazılamadı" });
            }
        }
        Act::Random => {
            let mut s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
            let mut rnd = |n: u64| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                (s >> 20) % n
            };
            let live: Vec<i32> = SCENES.iter().filter(|x| matches!(x.2, Kind::Field | Kind::Sprite)).map(|x| x.0).collect();
            let h = rnd(1000) as f32 / 1000.0;
            let h2 = h + 0.12 + rnd(400) as f32 / 1000.0;
            let scene = live[rnd(live.len() as u64) as usize];
            let (sz, de, bd) = (25 + rnd(60) as i32, 35 + rnd(60) as i32, rnd(3) as i32);
            change(|c| {
                let mut n = Config::default();
                n.set(Scene, scene);
                n.set(C1, to_u32(hsv(h, 0.7, 0.14)) as i32);
                n.set(C2, to_u32(hsv(h, 0.75, 1.0)) as i32);
                n.set(C3, to_u32(hsv(h2, 0.65, 1.0)) as i32);
                n.set(BgAlpha, 85);
                n.set(Size, sz);
                n.set(Density, de);
                n.set(Border, bd);
                n.set(BorderFlow, 1);
                n.set(TextOn, 1);
                n.set(SearchClear, 1);
                n.set(IndOn, 1);
                n.set(IndColor, to_u32(hsv(h, 0.6, 1.0)) as i32);
                c.apply_look(&n);
            });
        }
        Act::Reset => {
            if confirm("Tüm görünüm ayarları varsayılana dönsün mü?") {
                change(|c| c.apply_look(&Config::default()));
            }
        }
        Act::RestartExplorer => {
            if confirm("Görev çubuğu ve açık klasör pencereleri kapanıp yeniden açılacak. Devam edilsin mi?") {
                taskbar::kill_explorer();
                // Windows normalde kendisi baslatir; baslatmazsa biz baslatalim.
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    if taskbar::find_taskbars().is_empty() {
                        taskbar::start_explorer();
                    }
                });
            }
        }
        Act::Slider(_) | Act::Hsv(..) => {}
    }
    refresh();
}

fn drag_to() {
    if let Some((k, v)) = ui(|u| u.drag_value()).flatten() {
        if cfg().get(k) != v {
            change(|c| c.set(k, v));
        }
        refresh();
    }
}

fn scroll_by(d: f32) {
    ui(|u| u.scroll = (u.scroll + d).clamp(0.0, u.max_scroll));
    refresh();
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let xy = || ((l & 0xFFFF) as i16 as f32, ((l >> 16) & 0xFFFF) as i16 as f32);
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let c = cfg();
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut rc: RECT = core::mem::zeroed();
            GetClientRect(h, &mut rc);
            ui(|u| {
                u.resize(rc.right, rc.bottom);
                u.paint(&c);
                if u.scroll > u.max_scroll {
                    u.scroll = u.max_scroll;
                    u.paint(&c);
                }
                BitBlt(dc, 0, 0, u.w, u.h, u.dc, 0, 0, SRCCOPY);
            });
            EndPaint(h, &ps);
        }
        WM_TIMER => {
            // Arka plandayken ya da kucultulmusken islemci harcama.
            if IsIconic(h) == 0 && GetForegroundWindow() == h {
                InvalidateRect(h, null(), 0);
            }
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            let mut t = TRACKMOUSEEVENT { cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            let drag = ui(|u| {
                u.mouse = (x / u.k, y / u.k);
                let hot = u.find(u.mouse.0, u.mouse.1).map(|h| h.act.clone());
                if hot != u.hot {
                    u.hot = hot;
                    InvalidateRect(h, null(), 0);
                }
                SetCursor(LoadCursorW(null_mut(), if u.hot.is_some() || u.drag.is_some() { IDC_HAND } else { IDC_ARROW }));
                u.drag.is_some()
            });
            if drag == Some(true) {
                drag_to();
            }
        }
        WM_MOUSELEAVE => {
            ui(|u| {
                u.mouse = (-1.0, -1.0);
                u.hot = None;
            });
            refresh();
        }
        WM_SETCURSOR if (l & 0xFFFF) as u32 == HTCLIENT => return 1,
        WM_LBUTTONDOWN => {
            let (x, y) = xy();
            let act = ui(|u| {
                u.mouse = (x / u.k, y / u.k);
                let hit = u.find(u.mouse.0, u.mouse.1)?;
                if matches!(hit.act, Act::Slider(_) | Act::Hsv(..)) {
                    u.drag = Some(Hit { rc: hit.rc, act: hit.act.clone(), track: hit.track });
                    SetCapture(h);
                    return None;
                }
                Some(hit.act.clone())
            })
            .flatten();
            match act {
                Some(a) => perform(a),
                None => drag_to(),
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if ui(|u| u.drag.take()).flatten().is_some() {
                ReleaseCapture();
                refresh();
            }
        }
        // Sag tik: ayari varsayilana dondur / kendi temasini sil.
        WM_RBUTTONUP => {
            let (x, y) = xy();
            match ui(|u| u.find(x / u.k, y / u.k).map(|h| h.act.clone())).flatten() {
                Some(Act::Slider(k) | Act::Pick(k) | Act::Choose(k, _)) => {
                    change(|c| c.set(k, k.default()));
                    refresh();
                }
                Some(Act::Mine(p)) if confirm("Bu tema silinsin mi?") => {
                    let _ = std::fs::remove_file(p);
                    ui(|u| u.load_mine());
                    refresh();
                }
                _ => {}
            }
        }
        WM_MOUSEWHEEL => scroll_by(-((w >> 16) as i16 as f32) * 0.8),
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE => {
                DestroyWindow(h);
            }
            VK_DOWN => scroll_by(60.0),
            VK_UP => scroll_by(-60.0),
            VK_NEXT => scroll_by(400.0),
            VK_PRIOR => scroll_by(-400.0),
            k if (0x31..=0x36).contains(&k) => perform(Act::Page((k - 0x31) as usize)),
            _ => {}
        },
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            ui(|u| u.set_dpi((w & 0xFFFF) as f32 / 96.0));
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_GETMINMAXINFO => {
            let k = GetDpiForWindow(h) as f32 / 96.0;
            let m = &mut *(l as *mut MINMAXINFO);
            m.ptMinTrackSize = POINT { x: (820.0 * k) as i32, y: (520.0 * k) as i32 };
        }
        WM_SIZE => refresh(),
        WM_DESTROY => {
            UI.with(|u| u.borrow_mut().take());
            crate::trim_soon();
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

const _: () = assert!(FONTS.len() == 6);

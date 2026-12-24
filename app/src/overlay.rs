//! Cizim is parcacigi: her gorev cubugunun hemen arkasinda duran, tiklamalari
//! geciren katmanli pencereler. Hareketsiz sahnede hicbir sey cizmez.

use core::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

use rusttb_engine::{fx::BANDS, render, Config, Input, Key, Kind, Renderer};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::audio::Audio;
use crate::media::{Media, Source};
use crate::{taskbar, util::wide, WM_APP_NATIVE};

const CLASS: &str = "RustTB_Overlay";
const WM_WAKE: u32 = WM_APP + 40;

static CFG: Mutex<Option<Config>> = Mutex::new(None);
static ERROR: Mutex<String> = Mutex::new(String::new());
static THREAD: AtomicU32 = AtomicU32::new(0);
/// Pencere olaylari: yeniden kontrol gerek.
static CHECK: AtomicBool = AtomicBool::new(true);
/// Son bir saniyede cizilen kare, cizilen cubuk sayisi, ses acik mi.
pub static FPS: AtomicU32 = AtomicU32::new(0);
pub static BARS: AtomicU32 = AtomicU32::new(0);
pub static AUDIO_ON: AtomicBool = AtomicBool::new(false);

/// Medya hatasi (bos = sorun yok).
pub fn error() -> String {
    ERROR.lock().map(|e| e.clone()).unwrap_or_default()
}

pub fn start(main: HWND) -> std::thread::JoinHandle<()> {
    let main = main as usize;
    std::thread::spawn(move || unsafe { run(main as HWND) })
}

/// Yeni ayarlari cizim is parcacigina iletir.
pub fn update(c: &Config) {
    *CFG.lock().unwrap() = Some(c.clone());
    wake(WM_WAKE);
}

pub fn stop() {
    wake(WM_QUIT);
}

fn wake(msg: u32) {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe { PostThreadMessageW(t, msg, 0, 0) };
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Mode {
    Run,
    Pause,
    Hide,
    /// Windows'un kendi gorunumu.
    Native,
}

impl Mode {
    fn of(v: i32) -> Mode {
        [Mode::Run, Mode::Pause, Mode::Hide, Mode::Native][v.clamp(0, 3) as usize]
    }
}

/// Arka planda acilan medya.
struct Opened(Source, Result<Media, String>);
// SAFETY: Tum is parcaciklari ayni COM apartmaninda (MTA) calisir ve medya
// ayni anda yalnizca tek is parcacigi tarafindan kullanilir.
unsafe impl Send for Opened {}

struct Bar {
    tray: HWND,
    win: HWND,
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u32,
    rc: RECT,
    dpi: f32,
    mode: Mode,
    shown: bool,
    dirty: bool,
    /// Fare isiginin gucu ve son konumu.
    glow: f32,
    mouse: (f32, f32),
    hook: HWINEVENTHOOK,
}

impl Bar {
    unsafe fn new(tray: HWND) -> Bar {
        let class = wide(CLASS);
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let win = CreateWindowExW(ex, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        let mut pid = 0;
        let tid = GetWindowThreadProcessId(tray, &mut pid);
        // Otomatik gizlemede cubugu kare kare izlemek icin.
        let hook = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, null_mut(), Some(on_move), pid, tid, WINEVENT_OUTOFCONTEXT);
        Bar {
            tray,
            win,
            dc: CreateCompatibleDC(null_mut()),
            bmp: null_mut(),
            bits: null_mut(),
            rc: core::mem::zeroed(),
            dpi: 1.0,
            mode: Mode::Run,
            shown: false,
            dirty: true,
            glow: 0.0,
            mouse: (0.0, 0.0),
            hook,
        }
    }

    fn size(&self) -> (usize, usize) {
        ((self.rc.right - self.rc.left).max(0) as usize, (self.rc.bottom - self.rc.top).max(0) as usize)
    }

    unsafe fn free_bitmap(&mut self) {
        if !self.bmp.is_null() {
            SelectObject(self.dc, GetStockObject(DEFAULT_GUI_FONT));
            DeleteObject(self.bmp);
            self.bmp = null_mut();
            self.bits = null_mut();
        }
    }

    unsafe fn hide(&mut self) {
        if self.shown {
            ShowWindow(self.win, SW_HIDE);
            self.shown = false;
        }
        self.free_bitmap();
    }

    /// Konum/boyut degisimini uygular.
    unsafe fn place(&mut self) {
        let mut rc: RECT = core::mem::zeroed();
        GetWindowRect(self.tray, &mut rc);
        let dpi = GetDpiForWindow(self.tray).max(96) as f32 / 96.0;
        let same_size = rc.right - rc.left == self.rc.right - self.rc.left && rc.bottom - rc.top == self.rc.bottom - self.rc.top;
        if !same_size || dpi != self.dpi {
            self.free_bitmap();
            self.dirty = true;
        } else if (rc.left, rc.top) != (self.rc.left, self.rc.top) && self.shown {
            SetWindowPos(self.win, null_mut(), rc.left, rc.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.rc = rc;
        self.dpi = dpi;
    }

    /// Cubuk ekranda gercekten gorunuyor mu? (otomatik gizleme)
    unsafe fn on_screen(&self) -> bool {
        let Some(m) = taskbar::monitor_rect(taskbar::monitor_of(self.tray)) else { return true };
        self.rc.bottom.min(m.bottom) - self.rc.top.max(m.top) > (4.0 * self.dpi) as i32
    }

    unsafe fn present(&mut self) {
        let (w, h) = self.size();
        let size = SIZE { cx: w as i32, cy: h as i32 };
        let pos = POINT { x: self.rc.left, y: self.rc.top };
        let zero = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(self.win, null_mut(), &pos, &size, self.dc, &zero, 0, &blend, ULW_ALPHA);
        if !self.shown {
            self.shown = true;
            SetWindowPos(self.win, self.tray, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        self.dirty = false;
    }

    unsafe fn draw(&mut self, r: &mut Renderer, c: &Config, i: &Input) {
        let (w, h) = self.size();
        if w < 4 || h < 4 {
            return;
        }
        if self.bmp.is_null() {
            let mut bi: BITMAPINFO = core::mem::zeroed();
            bi.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w as i32;
            bi.bmiHeader.biHeight = -(h as i32);
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut p = null_mut();
            self.bmp = CreateDIBSection(self.dc, &bi, DIB_RGB_COLORS, &mut p, null_mut(), 0);
            if self.bmp.is_null() {
                return;
            }
            self.bits = p as *mut u32;
            SelectObject(self.dc, self.bmp);
        }
        let px = core::slice::from_raw_parts_mut(self.bits, w * h);
        r.render(px, w, h, c, i);
        self.present();
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        unsafe {
            UnhookWinEvent(self.hook);
            self.free_bitmap();
            DeleteDC(self.dc);
            DestroyWindow(self.win);
        }
    }
}

unsafe extern "system" fn on_move(_: HWINEVENTHOOK, _: u32, hwnd: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == OBJID_WINDOW && !hwnd.is_null() && GetParent(hwnd).is_null() {
        CHECK.store(true, Relaxed);
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    CHECK.store(true, Relaxed);
}

fn on_battery() -> bool {
    unsafe {
        let mut s: SYSTEM_POWER_STATUS = core::mem::zeroed();
        GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0
    }
}

/// Cubuk listesini ve her cubugun durumunu gunceller.
unsafe fn sync(bars: &mut Vec<Bar>, c: &Config, main: HWND) {
    let trays = taskbar::find_taskbars();
    bars.retain(|b| trays.contains(&b.tray));
    for t in &trays {
        if !bars.iter().any(|b| b.tray == *t) {
            bars.push(Bar::new(*t));
        }
    }
    let full = taskbar::fullscreen_monitor();
    let max = if c.get(Key::OnMax) != 0 { taskbar::maximized_monitors() } else { Vec::new() };
    let bat = if c.get(Key::OnBattery) != 0 && on_battery() { Mode::of(c.get(Key::OnBattery)) } else { Mode::Run };
    let visible = c.on(Key::Enabled) && render::visible(c);
    for (i, b) in bars.iter_mut().enumerate() {
        b.place();
        let mon = taskbar::monitor_of(b.tray);
        let mut m = if max.contains(&mon) { bat.max(Mode::of(c.get(Key::OnMax))) } else { bat };
        if i == 0 {
            PostMessageW(main, WM_APP_NATIVE, (m == Mode::Native) as WPARAM, 0);
        }
        if !visible || full == Some(mon) || IsWindowVisible(b.tray) == 0 || !b.on_screen() {
            m = m.max(Mode::Hide);
        }
        if m >= Mode::Hide {
            b.hide();
        } else if b.mode >= Mode::Hide {
            b.dirty = true;
        }
        b.mode = m;
        if b.shown && GetWindow(b.win, GW_HWNDPREV) != b.tray {
            SetWindowPos(b.win, b.tray, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    BARS.store(bars.iter().filter(|b| b.shown).count() as u32, Relaxed);
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

unsafe fn run(main: HWND) {
    CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
    let mut msg: MSG = core::mem::zeroed();
    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE); // ileti kuyrugunu olustur
    THREAD.store(GetCurrentThreadId(), Relaxed);

    let class = wide(CLASS);
    let mut wc: WNDCLASSEXW = core::mem::zeroed();
    wc.cbSize = core::mem::size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = GetModuleHandleW(null());
    wc.lpszClassName = class.as_ptr();
    RegisterClassExW(&wc);

    let hook = |a, b| SetWinEventHook(a, b, null_mut(), Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    let hooks = [
        hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        hook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
        hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    ];
    let mut timer = CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
    if timer.is_null() {
        timer = CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS);
    }

    let clock = Instant::now();
    let (tx, rx) = std::sync::mpsc::channel::<Opened>();
    let mut r = Renderer::default();
    let mut bars: Vec<Bar> = Vec::new();
    let mut c = Config::default();
    c.set(Key::Enabled, 0); // ilk ayar gelene kadar bir sey cizme
    let mut audio: Option<Audio> = None;
    let mut media: Option<(Source, Option<Media>)> = None;
    let (mut t, mut last, mut due) = (0f64, 0f64, 0f64);
    let (mut next_sync, mut fps_at, mut frames) = (0f64, 0f64, 0u32);

    'main: loop {
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                break 'main;
            }
            DispatchMessageW(&msg);
        }
        let now = clock.elapsed().as_secs_f64();
        let new = CFG.lock().unwrap().take();
        if let Some(n) = new {
            c = n;
            bars.iter_mut().for_each(|b| b.dirty = true);
            next_sync = 0.0;
        }
        if CHECK.swap(false, Relaxed) || now >= next_sync {
            next_sync = now + 1.0;
            sync(&mut bars, &c, main);
        }
        let active = bars.iter().any(|b| b.mode == Mode::Run);

        // Medya
        while let Ok(Opened(src, r)) = rx.try_recv() {
            // Bu arada baska dosya secildiyse sonuc atilir.
            if let Some(m) = media.as_mut().filter(|m| m.0 == src) {
                *ERROR.lock().unwrap() = r.as_ref().err().cloned().unwrap_or_default();
                m.1 = r.ok();
                bars.iter_mut().for_each(|b| b.dirty = true);
            }
        }
        if c.on(Key::Enabled) && c.kind() == Kind::Media {
            if let Some(b) = bars.iter().max_by_key(|b| b.size().0) {
                let (_, _, w, h) = render::inner(&c, b.size().0, b.size().1, b.dpi);
                let src = Source::of(&c, w, h);
                if media.as_ref().is_none_or(|m| m.0 != src) && w > 4 {
                    // Acilis saniyeler surebilir (ag surucusu, ilk video); cizim beklemesin.
                    ERROR.lock().unwrap().clear();
                    media = Some((src.clone(), None));
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
                        let r = Media::open(&src, now);
                        let _ = tx.send(Opened(src, r));
                        wake(WM_WAKE);
                    });
                }
            }
        } else if media.take().is_some() || (c.kind() != Kind::Media && !ERROR.lock().unwrap().is_empty()) {
            ERROR.lock().unwrap().clear();
        }
        // Ses
        let want = c.on(Key::Enabled) && active && render::needs_audio(&c);
        if !want {
            audio = None;
        } else if audio.is_none() {
            audio = Some(Audio::default());
        }

        let m_moving = media.as_ref().and_then(|m| m.1.as_ref()).is_some_and(|m| m.moving());
        let moving = active && c.on(Key::Enabled) && (render::animated(&c) || m_moving);
        let glow = active && c.on(Key::Enabled) && c.get(Key::MouseGlow) > 0;
        let step = 1.0 / c.get(Key::Fps).max(1) as f64;

        if now >= due || bars.iter().any(|b| b.dirty) {
            let dt = (now - last).clamp(0.0, 0.1);
            last = now;
            if active {
                t = (t + dt * c.get(Key::Speed) as f64 / 50.0) % 7200.0;
            }
            if moving {
                if let Some((_, Some(m))) = &mut media {
                    m.advance(now);
                }
            }
            let bands = match &mut audio {
                Some(a) => {
                    a.update(now, c.pct(Key::AudioGain));
                    AUDIO_ON.store(a.active(), Relaxed);
                    a.spec.bands
                }
                None => {
                    AUDIO_ON.store(false, Relaxed);
                    [0.0; BANDS]
                }
            };
            let mut cur = POINT { x: -1, y: -1 };
            if glow {
                GetCursorPos(&mut cur);
            }
            let mut drew = false;
            for b in bars.iter_mut().filter(|b| b.mode < Mode::Hide) {
                let mut lit = false;
                if glow && b.mode == Mode::Run {
                    let inside = cur.x >= b.rc.left && cur.x < b.rc.right && cur.y >= b.rc.top && cur.y < b.rc.bottom;
                    let pos = ((cur.x - b.rc.left) as f32, (cur.y - b.rc.top) as f32);
                    let to = inside as i32 as f32;
                    lit = (to - b.glow).abs() > 0.02 || (inside && pos != b.mouse);
                    b.glow += (to - b.glow) * (1.0 - (-dt as f32 * 9.0).exp());
                    if inside {
                        b.mouse = pos;
                    }
                }
                if b.dirty || lit || (moving && b.mode == Mode::Run) {
                    let frame = media.as_ref().and_then(|m| m.1.as_ref()).map(|m| m.frame());
                    let mouse = (b.glow > 0.01).then_some((b.mouse.0, b.mouse.1, b.glow));
                    b.draw(&mut r, &c, &Input { t: t as f32, dpi: b.dpi, audio: &bands, mouse, frame });
                    drew = true;
                }
            }
            frames += drew as u32;
            due = if now - due > step { now + step } else { due + step };
        }
        if now - fps_at >= 1.0 {
            FPS.store((frames as f64 / (now - fps_at)).round() as u32, Relaxed);
            fps_at = now;
            frames = 0;
        }

        // Bir sonraki ise kadar uyu.
        let until = if moving || glow { due.min(next_sync) } else { next_sync };
        let wait = -(((until - clock.elapsed().as_secs_f64()).max(0.0005)) * 1e7) as i64;
        SetWaitableTimer(timer, &wait, 0, None, null(), 0);
        MsgWaitForMultipleObjectsEx(1, &timer, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
    drop(audio);
    drop(media);
    bars.clear();
    hooks.iter().for_each(|h| {
        UnhookWinEvent(*h);
    });
    CloseHandle(timer);
}

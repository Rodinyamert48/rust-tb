//! RustTB 2 — Windows 11 gorev cubugu icin canli sahneler ve gorunum ayarlari.
//!
//! * Ana is parcacigi: tepsi simgesi, ayarlar, Explorer baglantisi (XAML kurallari).
//! * Cizim is parcacigi (`overlay`): gorev cubugunun arkasindaki canli sahne.
//! * Ayarlar penceresi (`ui`) yalnizca acikken bellekte durur.
//! * Cikista (ya da uygulama coksesi halinde DLL tarafindan) her sey geri alinir.

#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg(windows)]

mod audio;
mod media;
mod overlay;
mod taskbar;
mod tweaks;
mod ui;
mod util;
mod xaml;

use core::ptr::{null, null_mut};
use std::cell::RefCell;
use std::path::PathBuf;

use rusttb_engine::{presets::PRESETS, style, Config, Key};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use util::wide;

const MAIN_CLASS: &str = "RustTB_Main2";

const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_INJECTED: u32 = WM_APP + 3;
/// Cizim is parcacigindan: Windows'un kendi gorunumune don (1) / geri gel (0).
pub const WM_APP_NATIVE: u32 = WM_APP + 4;

const T_LINK: usize = 1;
const T_RULES: usize = 2;
const T_SAVE: usize = 3;
const T_TRIM: usize = 4;

const CMD_SETTINGS: usize = 1;
const CMD_TOGGLE: usize = 2;
const CMD_EXIT: usize = 3;
const CMD_PRESET: usize = 100;

/// Explorer baglantisinin gercek durumu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Link {
    Waiting,
    /// Eslesen ve basariyla uygulanan ayar sayisi.
    Ok(u32, u32),
    Failed(i32),
}

struct App {
    cfg: Config,
    main: HWND,
    link: Link,
    injecting: bool,
    /// Baglandiktan sonra kac kez daha sayim yenilenecek.
    settle: u32,
    native: bool,
    msg_created: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|a| f(a.borrow_mut().as_mut().expect("app")))
}

pub fn cfg() -> Config {
    app(|a| a.cfg.clone())
}

pub fn link() -> Link {
    app(|a| a.link)
}

/// Ayari degistirir; sahne hemen, stiller ve dosya kisa bir gecikmeyle guncellenir.
pub fn change(f: impl FnOnce(&mut Config)) {
    let (c, main) = app(|a| {
        f(&mut a.cfg);
        (a.cfg.clone(), a.main)
    });
    overlay::update(&c);
    unsafe {
        SetTimer(main, T_RULES, 70, None);
        SetTimer(main, T_SAVE, 800, None);
    }
}

pub fn data_dir() -> PathBuf {
    let d = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("RustTB");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn config_path() -> PathBuf {
    data_dir().join("config.ini")
}

fn save() {
    let text = cfg().to_text();
    // Yarida kalan yazma ayarlari bozmasin.
    let tmp = data_dir().join("config.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, config_path());
    }
}

/// Kurallari Explorer'a gonderir ve sonucu kaydeder.
fn send_rules() {
    let (main, text) = app(|a| {
        let on = a.cfg.on(Key::Enabled) && !a.native;
        (a.main, if on { style::rules(&a.cfg) } else { String::new() })
    });
    // Gonderim sirasinda pencerelerimize ileti gelebilir; APP odunc alinmis olmamali.
    let r = xaml::command(main, 1, &text);
    app(|a| {
        if let Some((m, ok)) = r {
            a.link = Link::Ok(m, ok);
        } else if matches!(a.link, Link::Ok(..)) {
            a.link = Link::Waiting;
        }
    });
    ui::refresh();
}

fn link_tick() {
    if xaml::bridges().is_empty() {
        let main = app(|a| {
            if matches!(a.link, Link::Ok(..)) {
                a.link = Link::Waiting;
            }
            let go = !a.injecting && !taskbar::find_taskbars().is_empty();
            a.injecting |= go;
            a.settle = 6;
            go.then_some(a.main)
        });
        if let Some(m) = main {
            xaml::inject_async(m, WM_APP_INJECTED);
        }
        return;
    }
    let (main, settle) = app(|a| {
        a.settle = a.settle.saturating_sub(1);
        (a.main, a.settle)
    });
    if settle > 0 {
        send_rules();
    } else {
        unsafe { SetTimer(main, T_LINK, 15_000, None) };
    }
}

// ---------------------------------------------------------------------------
// Tepsi
// ---------------------------------------------------------------------------

fn tray_icon(main: HWND, add: bool) {
    unsafe {
        let mut n: NOTIFYICONDATAW = core::mem::zeroed();
        n.cbSize = core::mem::size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = main;
        n.uID = 1;
        if add {
            n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            n.uCallbackMessage = WM_APP_TRAY;
            n.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as _);
            for (d, s) in n.szTip.iter_mut().zip(wide("RustTB — görev çubuğu sahneleri")) {
                *d = s;
            }
            Shell_NotifyIconW(NIM_ADD, &n);
        } else {
            Shell_NotifyIconW(NIM_DELETE, &n);
        }
    }
}

fn tray_menu(main: HWND) {
    let on = cfg().on(Key::Enabled);
    unsafe {
        let m = CreatePopupMenu();
        let sub = CreatePopupMenu();
        for (i, p) in PRESETS.iter().enumerate() {
            AppendMenuW(sub, MF_STRING, CMD_PRESET + i, wide(p.name).as_ptr());
        }
        AppendMenuW(m, MF_STRING, CMD_SETTINGS, wide("Ayarlar").as_ptr());
        AppendMenuW(m, MF_POPUP, sub as usize, wide("Temalar").as_ptr());
        AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { 0 }, CMD_TOGGLE, wide("Etkin").as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, CMD_EXIT, wide("Çıkış").as_ptr());
        SetMenuDefaultItem(m, CMD_SETTINGS as u32, 0);
        let mut p: POINT = core::mem::zeroed();
        GetCursorPos(&mut p);
        SetForegroundWindow(main);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, main, null()) as usize;
        DestroyMenu(m);
        match cmd {
            CMD_SETTINGS => ui::open(None),
            CMD_TOGGLE => change(|c| c.set(Key::Enabled, !on as i32)),
            CMD_EXIT => {
                DestroyWindow(main);
            }
            n if n >= CMD_PRESET => change(|c| c.apply_look(&PRESETS[n - CMD_PRESET].config())),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Komut satiri (ikinci kopya, komutlarini calisana iletir)
// ---------------------------------------------------------------------------

fn run_args(args: &[String]) {
    let mut i = 0;
    let next = |i: &mut usize| {
        *i += 1;
        args.get(*i).cloned().unwrap_or_default()
    };
    while i < args.len() {
        match args[i].as_str() {
            "--settings" => ui::open(next(&mut i).parse().ok()),
            "--close-settings" => ui::close(),
            "--load" => {
                if let Ok(t) = std::fs::read_to_string(next(&mut i)) {
                    change(|c| *c = Config::parse(&t));
                }
            }
            "--preset" => {
                let n: usize = next(&mut i).parse().unwrap_or(0);
                if let Some(p) = PRESETS.get(n) {
                    change(|c| c.apply_look(&p.config()));
                }
            }
            "--set" => {
                let v = next(&mut i);
                change(|c| *c = Config::parse(&format!("{}\n{v}", c.to_text())));
            }
            "--status" => {
                let _ = std::fs::write(next(&mut i), status());
            }
            // Sorun bildirmek icin: gorev cubugunun ic yapisi ve kural gunlugu.
            "--dump" => {
                xaml::command(null_mut(), 2, &next(&mut i));
            }
            // Gelistirme: ham XAML kurallarini dener.
            "--rules" => {
                if let Ok(t) = std::fs::read_to_string(next(&mut i)) {
                    xaml::command(app(|a| a.main), 1, t.trim_start_matches('\u{feff}'));
                }
            }
            "--exit" => unsafe {
                PostMessageW(app(|a| a.main), WM_CLOSE, 0, 0);
            },
            _ => {}
        }
        i += 1;
    }
}

fn status() -> String {
    use std::sync::atomic::Ordering::Relaxed;
    let (ws, private) = util::memory_mb();
    let l = match link() {
        Link::Waiting => "waiting".into(),
        Link::Ok(m, ok) => format!("ok\nmatched={m}\napplied={ok}"),
        Link::Failed(hr) => format!("failed\nhr={hr:08X}"),
    };
    format!(
        "link={l}\nbars={}\nfps={}\naudio={}\nerror={}\nws={ws:.1}\nprivate={private:.1}\n",
        overlay::BARS.load(Relaxed),
        overlay::FPS.load(Relaxed),
        overlay::AUDIO_ON.load(Relaxed),
        overlay::error()
    )
}

const SEP: char = '\u{1f}';

/// Calisan kopya varsa argumanlari ona gonderir.
fn forward(args: &[String]) -> bool {
    let class = wide(MAIN_CLASS);
    unsafe {
        for _ in 0..50 {
            let h = FindWindowW(class.as_ptr(), null());
            if !h.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                AllowSetForegroundWindow(pid);
                let s = args.join(&SEP.to_string());
                let cd = COPYDATASTRUCT { dwData: 7, cbData: s.len() as u32, lpData: s.as_ptr() as *mut _ };
                let mut r = 0;
                SendMessageTimeoutW(h, WM_COPYDATA, 0, &cd as *const _ as LPARAM, SMTO_ABORTIFHUNG, 5000, &mut r);
                return r == 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    false
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            let cd = &*(l as *const COPYDATASTRUCT);
            if cd.dwData != 7 || cd.lpData.is_null() {
                return 0;
            }
            let b = core::slice::from_raw_parts(cd.lpData as *const u8, cd.cbData as usize);
            let args: Vec<String> = String::from_utf8_lossy(b).split(SEP).map(str::to_string).collect();
            run_args(&args);
            return 1;
        }
        WM_APP_TRAY => match l as u32 {
            WM_LBUTTONUP => ui::open(None),
            WM_RBUTTONUP | WM_CONTEXTMENU => tray_menu(h),
            _ => {}
        },
        WM_APP_INJECTED => {
            let hr = w as u32 as i32;
            app(|a| {
                a.injecting = false;
                if hr < 0 {
                    a.link = Link::Failed(hr);
                }
            });
            // Basarisizsa zamanlayici yeniden dener.
            SetTimer(h, T_LINK, if hr < 0 { 5000 } else { 1000 }, None);
            ui::refresh();
        }
        WM_APP_NATIVE => {
            let n = w != 0;
            if app(|a| core::mem::replace(&mut a.native, n) != n) {
                send_rules();
            }
        }
        WM_TIMER => match w {
            T_LINK => link_tick(),
            T_RULES => {
                KillTimer(h, T_RULES);
                send_rules();
            }
            T_SAVE => {
                KillTimer(h, T_SAVE);
                save();
            }
            T_TRIM => {
                KillTimer(h, T_TRIM);
                util::trim_memory();
            }
            _ => {}
        },
        WM_ENDSESSION if w != 0 => save(),
        WM_CLOSE => {
            DestroyWindow(h);
        }
        WM_DESTROY => {
            ui::close();
            save();
            tray_icon(h, false);
            xaml::command(null_mut(), 1, "");
            PostQuitMessage(0);
        }
        _ => {
            if msg != 0 && APP.with(|a| a.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.msg_created == msg))) {
                // Explorer yeniden basladi.
                tray_icon(h, true);
                app(|a| {
                    a.link = Link::Waiting;
                    a.settle = 6;
                });
                SetTimer(h, T_LINK, 1500, None);
                return 0;
            }
            return DefWindowProcW(h, msg, w, l);
        }
    }
    0
}

/// Ayarlar kapaninca kullanilmayan sayfalari geri ver.
pub fn trim_soon() {
    unsafe { SetTimer(app(|a| a.main), T_TRIM, 1500, None) };
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Calisan kopyanin klasoru farkli olabilir; yollari mutlak yap.
    for i in 1..args.len() {
        if matches!(args[i - 1].as_str(), "--load" | "--status" | "--dump" | "--rules") {
            if let Ok(p) = std::path::absolute(&args[i]) {
                args[i] = p.to_string_lossy().into_owned();
            }
        }
    }
    unsafe {
        let name = wide("RustTB_Tek_Kopya2");
        let _mutex = CreateMutexW(null(), 0, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if args.is_empty() {
                args = vec!["--settings".into()];
            }
            let ok = forward(&args);
            std::process::exit(!ok as i32);
        }
        if args.iter().any(|a| matches!(a.as_str(), "--exit" | "--status")) {
            std::process::exit(1); // calisan kopya yok
        }
        if util::windows_build() < 22000 {
            util::message_box(null_mut(), "RustTB 2, Windows 11 görev çubuğu için yapılmıştır. Bu sürümde çalışmaz.", "RustTB", MB_ICONWARNING);
            return;
        }
        let hinst = GetModuleHandleW(null());
        let class = wide(MAIN_CLASS);
        let mut wc: WNDCLASSEXW = core::mem::zeroed();
        wc.cbSize = core::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassExW(&wc);
        let msg_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());

        let text = std::fs::read_to_string(config_path());
        let first_run = text.is_err();
        let cfg = text.map(|t| Config::parse(&t)).unwrap_or_else(|_| PRESETS[0].config());
        APP.with(|a| {
            *a.borrow_mut() =
                Some(App { cfg: cfg.clone(), main: null_mut(), link: Link::Waiting, injecting: false, settle: 6, native: false, msg_created })
        });
        let main = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), wide("RustTB").as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        app(|a| a.main = main);
        // Yonetici olarak calisirken de Explorer ve ikinci kopya ulasabilsin.
        ChangeWindowMessageFilterEx(main, msg_created, MSGFLT_ALLOW, null_mut());
        ChangeWindowMessageFilterEx(main, WM_COPYDATA, MSGFLT_ALLOW, null_mut());

        tray_icon(main, true);
        let painter = overlay::start(main);
        overlay::update(&cfg);
        link_tick();
        SetTimer(main, T_LINK, 1500, None);
        SetTimer(main, T_TRIM, 6000, None);
        if first_run {
            save();
        }
        if first_run || !args.iter().any(|a| a == "--tray") {
            ui::open(None);
        }
        run_args(&args);

        let mut m: MSG = core::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        overlay::stop();
        let _ = painter.join();
    }
}

//! RustTB — Windows 10/11 icin cok dusuk RAM kullanan seffaf gorev cubugu.
//!
//! Mimari:
//! * Gizli bir ana pencere + bildirim alani (tepsi) simgesi.
//! * Bir zamanlayici, her gorev cubuguna (her monitor) durumuna gore
//!   akrilik / bulanik / seffaf / opak efekti uygular.
//! * Pencere olaylari (WinEvent kancalari) sadece "kirli" bayragi kurar;
//!   pencere taramasi yalnizca bir sey degistiginde yapilir.
//! * Windows 11'de XAML arka plani `rusttb_xaml.dll` ile seffaflastirilir.
//! * Ayarlar penceresi yalnizca acikken bellekte durur.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod config;
mod taskbar;
mod tweaks;
mod ui;
mod util;
mod xaml;

use core::ptr::{null, null_mut};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::core::HRESULT;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::HMONITOR;
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Controls::{InitCommonControlsEx, ICC_BAR_CLASSES, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use config::{Appearance, Config, Mode, TbState};
use util::wide;

pub const MAIN_CLASS: &str = "RustTB_Main";

pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const WM_APP_SHOW: u32 = WM_APP + 2;
pub const WM_APP_INJECTED: u32 = WM_APP + 3;

const TIMER_TICK: usize = 1;
const TIMER_EXPLORER: usize = 2;
const TIMER_TRIM: usize = 3;

const CMD_SETTINGS: usize = 1001;
const CMD_TOGGLE: usize = 1002;
const CMD_RESTART: usize = 1003;
const CMD_EXIT: usize = 1004;

/// Pencere durumlari degisti -> yeniden tara.
static DIRTY: AtomicBool = AtomicBool::new(true);
/// On plan penceresi degisti -> Baslat menusu kontrolu.
static FG_CHANGED: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum XamlStatus {
    NotNeeded,
    Idle,
    Injecting,
    Injected,
    Failed(HRESULT),
}

pub struct App {
    pub cfg: Config,
    pub main: HWND,
    pub settings: HWND,
    pub build: u32,
    taskbars: Vec<HWND>,
    /// Son uygulanan gorunum (None = Windows varsayilani).
    applied: Vec<(HWND, Option<Appearance>)>,
    scan: taskbar::Scan,
    start_mon: Option<HMONITOR>,
    xaml_sent: Option<u32>,
    pub xaml_status: XamlStatus,
    xaml_attempts: u32,
    xaml_fail_tick: u32,
    tick: u32,
    msg_taskbar_created: u32,
    hooks: Vec<HWINEVENTHOOK>,
    timer_ms: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Uygulama durumuna erisim. Yeniden girisli cagrilarda (modal donguler vb.)
/// `None` dondurur.
pub fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

impl App {
    pub fn is_win11(&self) -> bool {
        self.build >= 22000
    }

    fn refresh_taskbars(&mut self) {
        let tbs = taskbar::find_taskbars();
        if tbs != self.taskbars {
            self.taskbars = tbs;
            self.applied.retain(|(h, _)| self.taskbars.contains(h));
            DIRTY.store(true, Ordering::Relaxed);
        }
    }

    fn pick_state(&self, mon: HMONITOR) -> TbState {
        let c = &self.cfg;
        if c.state(TbState::Start).enabled && self.start_mon == Some(mon) {
            TbState::Start
        } else if c.state(TbState::Maximized).enabled && self.scan.maximized.contains(&mon) {
            TbState::Maximized
        } else if c.state(TbState::Visible).enabled
            && (self.scan.visible.contains(&mon) || self.scan.maximized.contains(&mon))
        {
            TbState::Visible
        } else {
            TbState::Desktop
        }
    }

    fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        if !self.cfg.enabled {
            return;
        }
        if self.taskbars.is_empty() || self.tick.is_multiple_of(40) {
            self.refresh_taskbars();
        }
        if FG_CHANGED.swap(false, Ordering::Relaxed) {
            self.start_mon = taskbar::start_menu_monitor(unsafe { GetForegroundWindow() });
        }
        if DIRTY.swap(false, Ordering::Relaxed) {
            self.scan = taskbar::scan_windows();
        }

        let mut any_active = false;
        for i in 0..self.taskbars.len() {
            let tb = self.taskbars[i];
            let st = self.pick_state(taskbar::monitor_of(tb));
            let ap = self.cfg.state(st).ap;
            let last = self.applied.iter().position(|(h, _)| *h == tb);
            if ap.mode != Mode::Normal {
                // Explorer efekti zaman zaman sifirlar; bu yuzden her tikte uygula.
                taskbar::apply(tb, &ap);
                any_active = true;
                match last {
                    Some(p) => self.applied[p].1 = Some(ap),
                    None => self.applied.push((tb, Some(ap))),
                }
            } else if let Some(p) = last {
                if self.applied[p].1.is_some() {
                    taskbar::restore(tb);
                    self.applied[p].1 = None;
                }
            }
        }
        self.update_xaml(any_active);
    }

    fn update_xaml(&mut self, any_active: bool) {
        if !self.is_win11() {
            self.xaml_status = XamlStatus::NotNeeded;
            return;
        }
        let want = if self.cfg.enabled && self.cfg.xaml && any_active {
            xaml::FLAG_FILL | if self.cfg.hide_stroke { xaml::FLAG_STROKE } else { 0 }
        } else {
            0
        };
        if self.xaml_sent == Some(want) {
            return;
        }
        if xaml::send(want, 0x0000_0000) {
            self.xaml_sent = Some(want);
            self.xaml_status = XamlStatus::Injected;
            return;
        }
        if want == 0 {
            // Kopru yok, geri alinacak bir sey de yok.
            self.xaml_sent = Some(0);
            return;
        }
        // Kopru henuz yuklenmemis: yukle.
        let retry_ok = match self.xaml_status {
            XamlStatus::Idle | XamlStatus::NotNeeded => true,
            XamlStatus::Failed(_) => {
                self.xaml_attempts < 3 && self.tick.wrapping_sub(self.xaml_fail_tick) > 30_000 / self.timer_ms.max(1)
            }
            _ => false,
        };
        if retry_ok && !self.taskbars.is_empty() {
            self.xaml_status = XamlStatus::Injecting;
            self.xaml_attempts += 1;
            xaml::inject_async(self.main, WM_APP_INJECTED);
        }
    }

    pub fn restore_all(&mut self) {
        for (h, ap) in self.applied.iter_mut() {
            if ap.is_some() {
                taskbar::restore(*h);
                *ap = None;
            }
        }
        if self.is_win11() && self.xaml_sent.is_some_and(|f| f != 0) {
            xaml::send(0, 0);
        }
        self.xaml_sent = None;
    }

    /// Ayarlar degisti: uygula (ve istenirse kaydet).
    pub fn config_changed(&mut self, save: bool) {
        if save {
            self.cfg.save();
        }
        DIRTY.store(true, Ordering::Relaxed);
        if !self.cfg.enabled {
            self.restore_all();
            unsafe { KillTimer(self.main, TIMER_TICK) };
            self.timer_ms = 0;
        } else {
            // Normal moda gecen gorev cubuklarinin geri yuklenmesi icin
            // uygulanan durumu koru; sadece zamanlayiciyi guncelle.
            if self.timer_ms != self.cfg.refresh_ms {
                self.timer_ms = self.cfg.refresh_ms;
                unsafe { SetTimer(self.main, TIMER_TICK, self.timer_ms, None) };
            }
            self.xaml_sent = None;
            self.tick();
        }
        self.update_tray();
    }

    fn add_tray(&self) {
        let mut nid = self.nid();
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
    }

    fn update_tray(&self) {
        let mut nid = self.nid();
        nid.uFlags = NIF_TIP;
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    fn remove_tray(&self) {
        let nid = self.nid();
        unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
    }

    fn nid(&self) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
        nid.cbSize = core::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.main;
        nid.uID = 1;
        nid.uCallbackMessage = WM_APP_TRAY;
        nid.hIcon = app_icon(false);
        let tip = if self.cfg.enabled { "RustTB — etkin" } else { "RustTB — devre dışı" };
        for (i, c) in tip.encode_utf16().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = c;
        }
        nid
    }
}

pub fn app_icon(large: bool) -> HICON {
    unsafe {
        let (cx, cy) = if large {
            (GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON))
        } else {
            (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON))
        };
        LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, cx, cy, LR_SHARED) as HICON
    }
}

unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        FG_CHANGED.store(true, Ordering::Relaxed);
        DIRTY.store(true, Ordering::Relaxed);
    } else if id_object == OBJID_WINDOW && id_child == CHILDID_SELF as i32 {
        DIRTY.store(true, Ordering::Relaxed);
    }
}

fn install_hooks() -> Vec<HWINEVENTHOOK> {
    let ranges = [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ];
    ranges
        .iter()
        .map(|&(a, b)| unsafe {
            SetWinEventHook(a, b, null_mut(), Some(win_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)
        })
        .filter(|h| !h.is_null())
        .collect()
}

fn show_tray_menu(hwnd: HWND) {
    let enabled = with_app(|a| a.cfg.enabled).unwrap_or(true);
    unsafe {
        let m = CreatePopupMenu();
        let s = wide("Ayarlar…");
        AppendMenuW(m, MF_STRING, CMD_SETTINGS, s.as_ptr());
        let s = wide("Etkin");
        AppendMenuW(m, MF_STRING | if enabled { MF_CHECKED } else { MF_UNCHECKED }, CMD_TOGGLE, s.as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        let s = wide("Explorer'ı yeniden başlat");
        AppendMenuW(m, MF_STRING, CMD_RESTART, s.as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        let s = wide("Çıkış");
        AppendMenuW(m, MF_STRING, CMD_EXIT, s.as_ptr());
        SetMenuDefaultItem(m, CMD_SETTINGS as u32, 0);

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(m, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
    }
}

pub fn restart_explorer() {
    let main = with_app(|a| {
        a.restore_all();
        a.main
    });
    taskbar::kill_explorer();
    if let Some(main) = main {
        // Windows genelde explorer'i kendisi yeniden baslatir; 4 sn sonra
        // hala yoksa biz baslatiriz.
        unsafe { SetTimer(main, TIMER_EXPLORER, 4000, None) };
    }
}

pub fn toggle_enabled() {
    with_app(|a| {
        a.cfg.enabled = !a.cfg.enabled;
        a.config_changed(true);
    });
    ui::refresh();
}

fn exit_app(hwnd: HWND) {
    ui::close();
    unsafe { DestroyWindow(hwnd) };
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            match wparam {
                TIMER_TICK => {
                    with_app(|a| a.tick());
                }
                TIMER_EXPLORER => {
                    KillTimer(hwnd, TIMER_EXPLORER);
                    if taskbar::find_taskbars().is_empty() {
                        taskbar::start_explorer();
                    }
                }
                TIMER_TRIM => {
                    KillTimer(hwnd, TIMER_TRIM);
                    util::trim_memory();
                }
                _ => {}
            }
            0
        }
        WM_APP_TRAY => {
            match lparam as u32 {
                WM_LBUTTONUP => ui::open(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_tray_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_APP_SHOW => {
            ui::open();
            0
        }
        WM_APP_INJECTED => {
            let hr = wparam as u32 as i32;
            with_app(|a| {
                if hr >= 0 {
                    a.xaml_status = XamlStatus::Injected;
                    a.xaml_attempts = 0;
                } else {
                    a.xaml_status = XamlStatus::Failed(hr);
                    a.xaml_fail_tick = a.tick;
                }
                a.xaml_sent = None;
            });
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                CMD_SETTINGS => ui::open(),
                CMD_TOGGLE => toggle_enabled(),
                CMD_RESTART => restart_explorer(),
                CMD_EXIT => exit_app(hwnd),
                _ => {}
            }
            0
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            DIRTY.store(true, Ordering::Relaxed);
            with_app(|a| a.refresh_taskbars());
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            with_app(|a| {
                a.restore_all();
                a.remove_tray();
                for h in a.hooks.drain(..) {
                    UnhookWinEvent(h);
                }
            });
            PostQuitMessage(0);
            0
        }
        _ => {
            let tc = with_app(|a| a.msg_taskbar_created).unwrap_or(0);
            if tc != 0 && msg == tc {
                // Explorer yeniden basladi.
                with_app(|a| {
                    a.taskbars.clear();
                    a.applied.clear();
                    a.xaml_sent = None;
                    a.xaml_attempts = 0;
                    if a.is_win11() {
                        a.xaml_status = XamlStatus::Idle;
                    }
                    a.add_tray();
                    a.refresh_taskbars();
                });
                DIRTY.store(true, Ordering::Relaxed);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

fn main() {
    unsafe {
        let mutex_name = wide("Local\\RustTB_SingleInstance");
        let _mutex = CreateMutexW(null(), 1, mutex_name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let cls = wide(MAIN_CLASS);
            let other = FindWindowW(cls.as_ptr(), null());
            if !other.is_null() {
                PostMessageW(other, WM_APP_SHOW, 0, 0);
            }
            return;
        }

        CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: core::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_BAR_CLASSES,
        };
        InitCommonControlsEx(&icc);

        let hinst = GetModuleHandleW(null());
        let cls = wide(MAIN_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(main_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: app_icon(true),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: app_icon(false),
        };
        RegisterClassExW(&wc);
        ui::register_class();

        // TaskbarCreated yayinini alabilmek icin gizli ust duzey pencere
        // (mesaj-only pencereler yayin almaz).
        let main = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            cls.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if main.is_null() {
            return;
        }

        let first_run = !Config::exists();
        let cfg = Config::load();
        if first_run {
            cfg.save();
        }
        let tc = wide("TaskbarCreated");
        let build = util::windows_build();
        let app = App {
            timer_ms: 0,
            cfg,
            main,
            settings: null_mut(),
            build,
            taskbars: Vec::new(),
            applied: Vec::new(),
            scan: Default::default(),
            start_mon: None,
            xaml_sent: None,
            xaml_status: if build >= 22000 { XamlStatus::Idle } else { XamlStatus::NotNeeded },
            xaml_attempts: 0,
            xaml_fail_tick: 0,
            tick: 0,
            msg_taskbar_created: RegisterWindowMessageW(tc.as_ptr()),
            hooks: install_hooks(),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));

        with_app(|a| {
            a.add_tray();
            a.refresh_taskbars();
            a.config_changed(false);
        });

        let args: Vec<String> = std::env::args().skip(1).collect();
        if first_run || args.iter().any(|a| a == "--settings" || a == "/settings") {
            ui::open();
        } else {
            SetTimer(main, TIMER_TRIM, 3000, None);
        }

        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if ui::is_dialog_message(&mut msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Ayarlar penceresi kapandiktan sonra RAM'i bosalt.
pub fn schedule_trim() {
    with_app(|a| unsafe {
        SetTimer(a.main, TIMER_TRIM, 1500, None);
    });
}

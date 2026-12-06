//! Ayarlar penceresi (yerel Win32 kontrolleri, DPI uyumlu).
//! Pencere kapatildiginda tamamen yok edilir; RAM'de yer kaplamaz.

use core::ptr::{null, null_mut};
use std::cell::Cell;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, SystemParametersInfoForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::{Config, Mode, TbState};
use crate::tweaks::{self, Tweak};
use crate::util::{message_box, wide};
use crate::{with_app, XamlStatus};

const CLASS: &str = "RustTB_Settings";
const W: i32 = 528;
const H: i32 = 566;

// Kontrol kimlikleri
const ID_ENABLED: u16 = 100;
const ID_MEM: u16 = 101;
const fn sid(state: usize, part: u16) -> u16 {
    200 + state as u16 * 10 + part
}
const P_CHECK: u16 = 1;
const P_MODE: u16 = 2;
const P_COLOR: u16 = 3;
const P_ALPHA: u16 = 4;
const P_VALUE: u16 = 5;
const ID_XAML: u16 = 300;
const ID_STROKE: u16 = 301;
const ID_XSTATUS: u16 = 302;
const ID_ALIGN: u16 = 400;
const ID_SEARCH: u16 = 401;
const ID_COMBINE: u16 = 402;
const ID_TASKVIEW: u16 = 403;
const ID_WIDGETS: u16 = 404;
const ID_AUTOHIDE: u16 = 405;
const ID_SECONDS: u16 = 406;
const ID_SHOWDESK: u16 = 407;
const ID_STARTUP: u16 = 408;
const ID_RESTART: u16 = 500;
const ID_DEFAULTS: u16 = 501;
const ID_CLOSE: u16 = 502;
const ID_STATIC: u16 = 600; // 600+ : etiketler ve gruplar

const TIMER_STATUS: usize = 9;

const SS_LEFT: u32 = 0;
const SS_RIGHT: u32 = 2;
const SS_NOPREFIX: u32 = 128;
const TBM_GETPOS: u32 = WM_USER;

#[derive(Clone, Copy)]
enum Kind {
    Check,
    Button,
    DefButton,
    Group,
    Label,
    LabelRight,
    Combo,
    Color,
    Slider,
}

struct Ctl {
    id: u16,
    kind: Kind,
    text: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn controls() -> Vec<Ctl> {
    let mut v = Vec::with_capacity(64);
    let mut sn = ID_STATIC;
    macro_rules! c {
        ($id:expr, $kind:expr, $text:expr, $x:expr, $y:expr, $w:expr, $h:expr) => {
            v.push(Ctl { id: $id, kind: $kind, text: String::from($text), x: $x, y: $y, w: $w, h: $h })
        };
    }
    // Kimlik gerektirmeyen etiketler / gruplar
    macro_rules! st {
        ($kind:expr, $text:expr, $x:expr, $y:expr, $w:expr, $h:expr) => {{
            c!(sn, $kind, $text, $x, $y, $w, $h);
            sn += 1;
        }};
    }

    c!(ID_ENABLED, Kind::Check, "RustTB etkin", 16, 12, 220, 22);
    c!(ID_MEM, Kind::LabelRight, "", 260, 14, W - 276, 20);

    // --- Gorunum ---
    st!(Kind::Group, "Görünüm", 10, 40, W - 20, 182);
    st!(Kind::Label, "Durum", 26, 62, 150, 18);
    st!(Kind::Label, "Efekt", 186, 62, 110, 18);
    st!(Kind::Label, "Renk", 304, 62, 44, 18);
    st!(Kind::Label, "Opaklık", 356, 62, 120, 18);
    for (i, s) in TbState::ALL.iter().enumerate() {
        let y = 84 + i as i32 * 33;
        c!(sid(i, P_CHECK), Kind::Check, s.label(), 26, y + 2, 156, 22);
        c!(sid(i, P_MODE), Kind::Combo, "", 186, y, 110, 240);
        c!(sid(i, P_COLOR), Kind::Color, "", 304, y, 42, 26);
        c!(sid(i, P_ALPHA), Kind::Slider, "", 352, y, 124, 28);
        c!(sid(i, P_VALUE), Kind::LabelRight, "", 474, y + 4, 36, 20);
    }

    // --- Windows 11 ---
    st!(Kind::Group, "Windows 11", 10, 230, W - 20, 98);
    c!(ID_XAML, Kind::Check, "XAML arka planını şeffaf yap (Windows 11 22H2+ için gerekli)", 26, 252, W - 52, 22);
    c!(ID_STROKE, Kind::Check, "Üst kenar çizgisini gizle", 26, 276, W - 52, 22);
    c!(ID_XSTATUS, Kind::Label, "", 26, 302, W - 52, 20);

    // --- Gorev cubugu ---
    st!(Kind::Group, "Görev çubuğu", 10, 338, W - 20, 170);
    st!(Kind::Label, "Hizalama", 26, 364, 80, 20);
    c!(ID_ALIGN, Kind::Combo, "", 108, 360, 130, 200);
    st!(Kind::Label, "Arama", 264, 364, 60, 20);
    c!(ID_SEARCH, Kind::Combo, "", 326, 360, 176, 200);
    st!(Kind::Label, "Birleştirme", 26, 396, 80, 20);
    c!(ID_COMBINE, Kind::Combo, "", 108, 392, 130, 200);
    c!(ID_TASKVIEW, Kind::Check, "Görev görünümü düğmesi", 26, 428, 230, 22);
    c!(ID_WIDGETS, Kind::Check, "Pencere öğeleri (Widgets)", 264, 428, 238, 22);
    c!(ID_AUTOHIDE, Kind::Check, "Otomatik gizle", 26, 452, 230, 22);
    c!(ID_SECONDS, Kind::Check, "Saatte saniyeleri göster", 264, 452, 238, 22);
    c!(ID_SHOWDESK, Kind::Check, "Masaüstünü göster köşesi", 26, 476, 230, 22);
    c!(ID_STARTUP, Kind::Check, "Windows ile başlat", 264, 476, 238, 22);

    // --- Dugmeler ---
    c!(ID_RESTART, Kind::Button, "Explorer'ı yeniden başlat", 10, 522, 184, 30);
    c!(ID_DEFAULTS, Kind::Button, "Varsayılanlar", 202, 522, 120, 30);
    c!(ID_CLOSE, Kind::DefButton, "Kapat", W - 120, 522, 110, 30);
    let _ = sn;
    v
}

thread_local! {
    static FONT: Cell<HFONT> = const { Cell::new(null_mut()) };
    static CUSTOM_COLORS: Cell<[u32; 16]> = const { Cell::new([0x00FFFFFF; 16]) };
}

fn hinst() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

fn scale(v: i32, dpi: u32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

fn item(hwnd: HWND, id: u16) -> HWND {
    unsafe { GetDlgItem(hwnd, id as i32) }
}

fn settings_hwnd() -> HWND {
    with_app(|a| a.settings).unwrap_or(null_mut())
}

pub fn register_class() {
    let cls = wide(CLASS);
    let wc = WNDCLASSEXW {
        cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(proc_),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst(),
        hIcon: crate::app_icon(true),
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: crate::app_icon(false),
    };
    unsafe { RegisterClassExW(&wc) };
}

/// Ayarlar penceresini acar (aciksa one getirir).
pub fn open() {
    let existing = settings_hwnd();
    unsafe {
        if !existing.is_null() {
            ShowWindow(existing, SW_SHOWNORMAL);
            SetForegroundWindow(existing);
            return;
        }
        let cls = wide(CLASS);
        let title = wide("RustTB — Ayarlar");
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            100,
            100,
            null_mut(),
            null_mut(),
            hinst(),
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        with_app(|a| a.settings = hwnd);
        let dpi = GetDpiForWindow(hwnd);
        resize_and_center(hwnd, dpi);
        create_controls(hwnd, dpi);
        refresh();
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        SetFocus(item(hwnd, ID_CLOSE));
        SetTimer(hwnd, TIMER_STATUS, 1000, None);
    }
}

pub fn close() {
    let h = settings_hwnd();
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
    }
}

pub fn is_dialog_message(msg: &mut MSG) -> bool {
    let h = settings_hwnd();
    !h.is_null() && unsafe { IsDialogMessageW(h, msg) } != 0
}

unsafe fn resize_and_center(hwnd: HWND, dpi: u32) {
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let mut rc = RECT { left: 0, top: 0, right: scale(W, dpi), bottom: scale(H, dpi) };
    AdjustWindowRectExForDpi(&mut rc, style, 0, ex, dpi);
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let mut work = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0);
    let x = work.left + ((work.right - work.left) - w) / 2;
    let y = work.top + ((work.bottom - work.top) - h) / 2;
    SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
}

unsafe fn make_font(dpi: u32) -> HFONT {
    let mut ncm: NONCLIENTMETRICSW = core::mem::zeroed();
    ncm.cbSize = core::mem::size_of::<NONCLIENTMETRICSW>() as u32;
    SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, ncm.cbSize, &mut ncm as *mut _ as *mut _, 0, dpi);
    CreateFontIndirectW(&ncm.lfMessageFont)
}

unsafe fn set_font(hwnd: HWND, dpi: u32) {
    let old = FONT.with(|f| f.get());
    let font = make_font(dpi);
    FONT.with(|f| f.set(font));
    for c in controls() {
        SendMessageW(item(hwnd, c.id), WM_SETFONT, font as WPARAM, 1);
    }
    if !old.is_null() {
        DeleteObject(old as HGDIOBJ);
    }
}

unsafe fn create_controls(hwnd: HWND, dpi: u32) {
    for c in controls() {
        let (class, style): (&str, u32) = match c.kind {
            Kind::Check => ("BUTTON", BS_AUTOCHECKBOX as u32 | WS_TABSTOP),
            Kind::Button => ("BUTTON", BS_PUSHBUTTON as u32 | WS_TABSTOP),
            Kind::DefButton => ("BUTTON", BS_DEFPUSHBUTTON as u32 | WS_TABSTOP),
            Kind::Group => ("BUTTON", BS_GROUPBOX as u32),
            Kind::Label => ("STATIC", SS_LEFT | SS_NOPREFIX),
            Kind::LabelRight => ("STATIC", SS_RIGHT | SS_NOPREFIX),
            Kind::Combo => ("COMBOBOX", CBS_DROPDOWNLIST as u32 | WS_VSCROLL | WS_TABSTOP),
            Kind::Color => ("BUTTON", BS_OWNERDRAW as u32 | WS_TABSTOP),
            Kind::Slider => ("msctls_trackbar32", TBS_NOTICKS | TBS_BOTH | WS_TABSTOP),
        };
        let cls = wide(class);
        let text = wide(&c.text);
        let h = CreateWindowExW(
            0,
            cls.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            scale(c.x, dpi),
            scale(c.y, dpi),
            scale(c.w, dpi),
            scale(c.h, dpi),
            hwnd,
            c.id as usize as HMENU,
            hinst(),
            null(),
        );
        if let Kind::Slider = c.kind {
            SendMessageW(h, TBM_SETRANGE, 1, (255 << 16) as LPARAM);
            SendMessageW(h, TBM_SETPAGESIZE, 0, 16);
        }
    }

    let add = |id: u16, items: &[&str]| {
        let h = item(hwnd, id);
        for s in items {
            let w = wide(s);
            SendMessageW(h, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
    };
    let modes: Vec<&str> = Mode::ALL.iter().map(|m| m.label()).collect();
    for i in 0..TbState::ALL.len() {
        add(sid(i, P_MODE), &modes);
    }
    add(ID_ALIGN, &["Sol", "Orta"]);
    add(ID_SEARCH, &["Gizli", "Yalnızca simge", "Arama kutusu", "Simge ve etiket"]);
    add(ID_COMBINE, &["Her zaman", "Görev çubuğu dolunca", "Asla"]);

    set_font(hwnd, dpi);
}

unsafe fn layout(hwnd: HWND, dpi: u32) {
    for c in controls() {
        MoveWindow(item(hwnd, c.id), scale(c.x, dpi), scale(c.y, dpi), scale(c.w, dpi), scale(c.h, dpi), 1);
    }
    set_font(hwnd, dpi);
}

fn set_check(hwnd: HWND, id: u16, on: bool) {
    unsafe { SendMessageW(item(hwnd, id), BM_SETCHECK, on as WPARAM, 0) };
}

fn get_check(hwnd: HWND, id: u16) -> bool {
    unsafe { SendMessageW(item(hwnd, id), BM_GETCHECK, 0, 0) == 1 }
}

fn set_combo(hwnd: HWND, id: u16, i: u32) {
    unsafe { SendMessageW(item(hwnd, id), CB_SETCURSEL, i as WPARAM, 0) };
}

fn get_combo(hwnd: HWND, id: u16) -> u32 {
    unsafe { SendMessageW(item(hwnd, id), CB_GETCURSEL, 0, 0).max(0) as u32 }
}

fn set_text(hwnd: HWND, id: u16, s: &str) {
    let w = wide(s);
    unsafe { SetWindowTextW(item(hwnd, id), w.as_ptr()) };
}

fn enable(hwnd: HWND, id: u16, on: bool) {
    unsafe { EnableWindow(item(hwnd, id), on as i32) };
}

fn pct(alpha: u8) -> String {
    format!("%{}", (alpha as u32 * 100 + 127) / 255)
}

/// Tum kontrolleri mevcut ayarlarla doldurur.
pub fn refresh() {
    let hwnd = settings_hwnd();
    if hwnd.is_null() {
        return;
    }
    let Some((cfg, win11)) = with_app(|a| (a.cfg.clone(), a.is_win11())) else { return };
    set_check(hwnd, ID_ENABLED, cfg.enabled);
    for (i, s) in TbState::ALL.iter().enumerate() {
        let sc = cfg.state(*s);
        set_check(hwnd, sid(i, P_CHECK), sc.enabled);
        set_combo(hwnd, sid(i, P_MODE), sc.ap.mode as u32);
        unsafe { SendMessageW(item(hwnd, sid(i, P_ALPHA)), TBM_SETPOS, 1, sc.ap.alpha as LPARAM) };
        set_text(hwnd, sid(i, P_VALUE), &pct(sc.ap.alpha));
    }
    set_check(hwnd, ID_XAML, cfg.xaml);
    set_check(hwnd, ID_STROKE, cfg.hide_stroke);
    enable(hwnd, ID_XAML, win11);
    enable(hwnd, ID_STROKE, win11 && cfg.xaml);

    set_combo(hwnd, ID_ALIGN, tweaks::get(Tweak::Alignment).min(1));
    set_combo(hwnd, ID_SEARCH, tweaks::get(Tweak::Search).min(3));
    set_combo(hwnd, ID_COMBINE, tweaks::get(Tweak::Combine).min(2));
    set_check(hwnd, ID_TASKVIEW, tweaks::get(Tweak::TaskView) != 0);
    set_check(hwnd, ID_WIDGETS, tweaks::get(Tweak::Widgets) != 0);
    set_check(hwnd, ID_AUTOHIDE, tweaks::get(Tweak::AutoHide) != 0);
    set_check(hwnd, ID_SECONDS, tweaks::get(Tweak::ClockSeconds) != 0);
    set_check(hwnd, ID_SHOWDESK, tweaks::get(Tweak::ShowDesktop) != 0);
    set_check(hwnd, ID_STARTUP, tweaks::get(Tweak::Startup) != 0);
    update_enables(hwnd, &cfg);
    update_status(hwnd);
}

fn update_enables(hwnd: HWND, cfg: &Config) {
    for (i, s) in TbState::ALL.iter().enumerate() {
        let sc = cfg.state(*s);
        let on = cfg.enabled && sc.enabled;
        enable(hwnd, sid(i, P_CHECK), cfg.enabled && *s != TbState::Desktop);
        enable(hwnd, sid(i, P_MODE), on);
        enable(hwnd, sid(i, P_COLOR), on && sc.ap.mode != Mode::Normal);
        let alpha_on = on && !matches!(sc.ap.mode, Mode::Normal | Mode::Opaque);
        enable(hwnd, sid(i, P_ALPHA), alpha_on);
        enable(hwnd, sid(i, P_VALUE), alpha_on);
        unsafe { InvalidateRect(item(hwnd, sid(i, P_COLOR)), null(), 1) };
    }
}

fn update_status(hwnd: HWND) {
    let Some((status, win11, xaml_on, enabled)) =
        with_app(|a| (a.xaml_status, a.is_win11(), a.cfg.xaml, a.cfg.enabled))
    else {
        return;
    };
    let connected = win11 && !crate::xaml::bridges().is_empty();
    let s = if !win11 {
        "Windows 10: XAML köprüsü gerekmez.".to_string()
    } else if !xaml_on {
        "XAML köprüsü kapalı (efekt Windows 11'de görünmeyebilir).".to_string()
    } else if connected {
        "Durum: Explorer'a bağlı ✓".to_string()
    } else {
        match status {
            XamlStatus::Injecting => "Durum: Explorer'a bağlanıyor…".to_string(),
            XamlStatus::Failed(hr) if hr == crate::xaml::E_DLL_MISSING => {
                "Durum: rusttb_xaml.dll bulunamadı (exe ile aynı klasöre koyun).".to_string()
            }
            XamlStatus::Failed(hr) => format!("Durum: bağlanamadı (0x{:08X}).", hr as u32),
            _ if !enabled => "Durum: RustTB devre dışı.".to_string(),
            _ => "Durum: efekt etkinleşince bağlanacak.".to_string(),
        }
    };
    set_text(hwnd, ID_XSTATUS, &s);
    set_text(hwnd, ID_MEM, &format!("RAM: {:.1} MB", crate::util::working_set_mb()));
}

/// Ayarlari degistirir ve uygular.
fn change(save: bool, f: impl FnOnce(&mut Config)) {
    let cfg = with_app(|a| {
        f(&mut a.cfg);
        a.config_changed(save);
        a.cfg.clone()
    });
    if let Some(cfg) = cfg {
        update_enables(settings_hwnd(), &cfg);
    }
}

fn state_of(id: u16) -> Option<(TbState, u16)> {
    if (200..240).contains(&id) {
        let i = ((id - 200) / 10) as usize;
        Some((TbState::ALL[i], (id - 200) % 10))
    } else {
        None
    }
}

fn pick_color(hwnd: HWND, st: TbState) {
    let Some(cur) = with_app(|a| a.cfg.state(st).ap.color) else { return };
    // 0xRRGGBB -> COLORREF (0x00BBGGRR)
    let to_ref = |c: u32| ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF);
    let mut custom = CUSTOM_COLORS.with(|c| c.get());
    let mut cc: CHOOSECOLORW = unsafe { core::mem::zeroed() };
    cc.lStructSize = core::mem::size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = hwnd;
    cc.rgbResult = to_ref(cur);
    cc.lpCustColors = custom.as_mut_ptr();
    cc.Flags = CC_FULLOPEN | CC_RGBINIT;
    // Modal dongu: bu sirada uygulama durumu odunc alinmamis olmali.
    if unsafe { ChooseColorW(&mut cc) } != 0 {
        CUSTOM_COLORS.with(|c| c.set(custom));
        let rgb = to_ref(cc.rgbResult); // ayni donusum tersini de yapar
        change(true, |c| c.state_mut(st).ap.color = rgb);
    }
}

fn set_tweak(hwnd: HWND, t: Tweak, value: u32) {
    if let Err(e) = tweaks::set(t, value) {
        let msg = if t == Tweak::Widgets && e == ERROR_ACCESS_DENIED {
            "Windows bu ayarı korumaya almış.\n\nPencere öğelerini Ayarlar > Kişiselleştirme > Görev çubuğu bölümünden değiştirebilirsiniz.".to_string()
        } else {
            format!("Ayar kaydedilemedi (hata {e}).")
        };
        message_box(hwnd, &msg, "RustTB", MB_ICONWARNING);
        refresh();
    }
}

unsafe fn on_command(hwnd: HWND, id: u16, code: u32) {
    if let Some((st, part)) = state_of(id) {
        match part {
            P_CHECK if code == BN_CLICKED => {
                let on = get_check(hwnd, id);
                change(true, |c| c.state_mut(st).enabled = on || st == TbState::Desktop);
            }
            P_MODE if code == CBN_SELCHANGE => {
                let m = Mode::from_index(get_combo(hwnd, id));
                change(true, |c| c.state_mut(st).ap.mode = m);
            }
            P_COLOR if code == BN_CLICKED => pick_color(hwnd, st),
            _ => {}
        }
        return;
    }
    let clicked = code == BN_CLICKED;
    let sel = code == CBN_SELCHANGE;
    match id {
        ID_ENABLED if clicked => {
            let on = get_check(hwnd, id);
            change(true, |c| c.enabled = on);
        }
        ID_XAML if clicked => {
            let on = get_check(hwnd, id);
            change(true, |c| c.xaml = on);
            enable(hwnd, ID_STROKE, on);
            update_status(hwnd);
        }
        ID_STROKE if clicked => {
            let on = get_check(hwnd, id);
            change(true, |c| c.hide_stroke = on);
        }
        ID_ALIGN if sel => set_tweak(hwnd, Tweak::Alignment, get_combo(hwnd, id)),
        ID_SEARCH if sel => set_tweak(hwnd, Tweak::Search, get_combo(hwnd, id)),
        ID_COMBINE if sel => set_tweak(hwnd, Tweak::Combine, get_combo(hwnd, id)),
        ID_TASKVIEW if clicked => set_tweak(hwnd, Tweak::TaskView, get_check(hwnd, id) as u32),
        ID_WIDGETS if clicked => set_tweak(hwnd, Tweak::Widgets, get_check(hwnd, id) as u32),
        ID_AUTOHIDE if clicked => set_tweak(hwnd, Tweak::AutoHide, get_check(hwnd, id) as u32),
        ID_SECONDS if clicked => set_tweak(hwnd, Tweak::ClockSeconds, get_check(hwnd, id) as u32),
        ID_SHOWDESK if clicked => set_tweak(hwnd, Tweak::ShowDesktop, get_check(hwnd, id) as u32),
        ID_STARTUP if clicked => set_tweak(hwnd, Tweak::Startup, get_check(hwnd, id) as u32),
        ID_RESTART if clicked => crate::restart_explorer(),
        ID_DEFAULTS if clicked => {
            change(true, |c| *c = Config::default());
            refresh();
        }
        ID_CLOSE if clicked => {
            DestroyWindow(hwnd);
        }
        // IsDialogMessage: Enter -> IDOK, ESC -> IDCANCEL
        1 | 2 => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

unsafe fn draw_color_button(dis: &DRAWITEMSTRUCT) {
    let Some(st) = state_of(dis.CtlID as u16).map(|s| s.0) else { return };
    let ap = with_app(|a| a.cfg.state(st).ap);
    let hdc = dis.hDC;
    let rc = dis.rcItem;
    FillRect(hdc, &rc, GetSysColorBrush(COLOR_WINDOW));
    let disabled = dis.itemState & ODS_DISABLED != 0;
    let fill = match ap {
        Some(ap) if !disabled => ((ap.color & 0xFF) << 16) | (ap.color & 0xFF00) | ((ap.color >> 16) & 0xFF),
        _ => 0x00E0E0E0,
    };
    let focus = dis.itemState & ODS_FOCUS != 0;
    let pen = CreatePen(PS_SOLID, if focus { 2 } else { 1 }, if focus { 0x00D77800 } else { 0x00A0A0A0 });
    let brush = CreateSolidBrush(fill);
    let op = SelectObject(hdc, pen as HGDIOBJ);
    let ob = SelectObject(hdc, brush as HGDIOBJ);
    let dpi = GetDpiForWindow(dis.hwndItem);
    let r = scale(6, dpi);
    let inset = scale(2, dpi);
    RoundRect(hdc, rc.left + inset, rc.top + inset, rc.right - inset, rc.bottom - inset, r, r);
    SelectObject(hdc, op);
    SelectObject(hdc, ob);
    DeleteObject(pen as HGDIOBJ);
    DeleteObject(brush as HGDIOBJ);
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            on_command(hwnd, (wparam & 0xFFFF) as u16, ((wparam >> 16) & 0xFFFF) as u32);
            0
        }
        WM_HSCROLL => {
            let ctl = lparam as HWND;
            let id = GetDlgCtrlID(ctl) as u16;
            if let Some((st, P_ALPHA)) = state_of(id) {
                let pos = SendMessageW(ctl, TBM_GETPOS, 0, 0).clamp(0, 255) as u8;
                let code = (wparam & 0xFFFF) as u32;
                // Surukleme sirasinda canli uygula, birakinca kaydet.
                let save = code == TB_ENDTRACK || code != TB_THUMBTRACK;
                set_text(hwnd, sid(st as usize, P_VALUE), &pct(pos));
                change(save, |c| c.state_mut(st).ap.alpha = pos);
            }
            0
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            draw_color_button(dis);
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetBkMode(hdc, TRANSPARENT as i32);
            GetSysColorBrush(COLOR_WINDOW) as LRESULT
        }
        WM_TIMER if wparam == TIMER_STATUS => {
            update_status(hwnd);
            0
        }
        WM_DPICHANGED => {
            let dpi = (wparam & 0xFFFF) as u32;
            let rc = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                rc.left,
                rc.top,
                rc.right - rc.left,
                rc.bottom - rc.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            layout(hwnd, dpi);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_STATUS);
            let f = FONT.with(|f| f.replace(null_mut()));
            if !f.is_null() {
                DeleteObject(f as HGDIOBJ);
            }
            with_app(|a| a.settings = null_mut());
            crate::schedule_trim();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

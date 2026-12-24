//! Gorev cubugu efektleri (SetWindowCompositionAttribute) ve pencere durum tespiti.

use core::ffi::c_void;
use core::ptr::null_mut;
use std::sync::OnceLock;

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{MonitorFromWindow, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::{Appearance, Mode};
use crate::util::{from_wide, wide};

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WinCompAttrData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_GRADIENT: u32 = 1;
const ACCENT_ENABLE_TRANSPARENTGRADIENT: u32 = 2;
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

type SwcaFn = unsafe extern "system" fn(HWND, *mut WinCompAttrData) -> BOOL;

fn swca() -> Option<SwcaFn> {
    static F: OnceLock<usize> = OnceLock::new();
    let p = *F.get_or_init(|| unsafe {
        let user32 = wide("user32.dll");
        let m = GetModuleHandleW(user32.as_ptr());
        if m.is_null() {
            return 0;
        }
        GetProcAddress(m, c"SetWindowCompositionAttribute".as_ptr() as *const u8).map_or(0, |f| f as usize)
    });
    (p != 0).then(|| unsafe { core::mem::transmute::<usize, SwcaFn>(p) })
}

pub fn set_accent(hwnd: HWND, state: u32, color: u32) {
    let Some(f) = swca() else { return };
    let mut policy = AccentPolicy { accent_state: state, accent_flags: 2, gradient_color: color, animation_id: 0 };
    let mut data = WinCompAttrData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: &mut policy as *mut _ as *mut c_void,
        cb_data: core::mem::size_of::<AccentPolicy>(),
    };
    unsafe {
        f(hwnd, &mut data);
    }
}

/// Gorunumu gorev cubuguna uygular. `Normal` icin hicbir sey yapmaz.
pub fn apply(hwnd: HWND, ap: &Appearance) {
    let state = match ap.mode {
        Mode::Normal => return,
        Mode::Opaque => ACCENT_ENABLE_GRADIENT,
        Mode::Clear => ACCENT_ENABLE_TRANSPARENTGRADIENT,
        Mode::Blur => ACCENT_ENABLE_BLURBEHIND,
        Mode::Acrylic => ACCENT_ENABLE_ACRYLICBLURBEHIND,
    };
    set_accent(hwnd, state, ap.abgr());
}

/// Windows'un kendi gorunumunu geri yukler.
pub fn restore(hwnd: HWND) {
    set_accent(hwnd, ACCENT_DISABLED, 0);
    unsafe {
        SendNotifyMessageW(hwnd, WM_DWMCOMPOSITIONCHANGED, 1, 0);
    }
}

/// Birincil + ikincil (diger monitorler) gorev cubuklari.
pub fn find_taskbars() -> Vec<HWND> {
    let mut v = Vec::with_capacity(4);
    unsafe {
        let primary = wide("Shell_TrayWnd");
        let h = FindWindowW(primary.as_ptr(), core::ptr::null());
        if !h.is_null() {
            v.push(h);
        }
        let secondary = wide("Shell_SecondaryTrayWnd");
        let mut prev: HWND = null_mut();
        loop {
            let h = FindWindowExW(null_mut(), prev, secondary.as_ptr(), core::ptr::null());
            if h.is_null() {
                break;
            }
            v.push(h);
            prev = h;
        }
    }
    v
}

pub fn monitor_of(hwnd: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }
}

/// Monitor basina pencere durumu.
#[derive(Default)]
pub struct Scan {
    pub visible: Vec<HMONITOR>,
    pub maximized: Vec<HMONITOR>,
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    from_wide(&buf[..n.max(0) as usize])
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut c_void, 4)
    };
    hr >= 0 && cloaked != 0
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let scan = &mut *(lparam as *mut Scan);
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW != 0 || ex & WS_EX_NOACTIVATE != 0 {
        return 1;
    }
    if !GetWindow(hwnd, GW_OWNER).is_null() && ex & WS_EX_APPWINDOW == 0 {
        return 1;
    }
    if GetWindowTextLengthW(hwnd) == 0 || is_cloaked(hwnd) {
        return 1;
    }
    let cls = class_name(hwnd);
    if matches!(
        cls.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "RustTB_Main" | "RustTB_Settings"
    ) {
        return 1;
    }
    let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
    if mon.is_null() {
        return 1;
    }
    if IsZoomed(hwnd) != 0 {
        if !scan.maximized.contains(&mon) {
            scan.maximized.push(mon);
        }
    } else if !scan.visible.contains(&mon) {
        scan.visible.push(mon);
    }
    1
}

pub fn scan_windows() -> Scan {
    let mut scan = Scan::default();
    unsafe {
        EnumWindows(Some(enum_proc), &mut scan as *mut Scan as LPARAM);
    }
    scan
}

/// On plandaki pencere Baslat menusu veya Arama ise, onun monitorunu dondurur.
pub fn start_menu_monitor(fg: HWND) -> Option<HMONITOR> {
    if fg.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(fg, &mut pid) };
    if pid == 0 {
        return None;
    }
    let name = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        from_wide(&buf[..len as usize])
    };
    let exe = name.rsplit('\\').next().unwrap_or("").to_ascii_lowercase();
    if matches!(
        exe.as_str(),
        "startmenuexperiencehost.exe" | "searchhost.exe" | "searchapp.exe" | "searchui.exe"
    ) {
        Some(monitor_of(fg))
    } else {
        None
    }
}

/// Explorer'i yeniden baslatir (sonlandirir; Windows otomatik yeniden baslatir).
pub fn kill_explorer() {
    unsafe {
        let tb = find_taskbars();
        let Some(&tray) = tb.first() else { return };
        let mut pid = 0u32;
        GetWindowThreadProcessId(tray, &mut pid);
        if pid == 0 {
            return;
        }
        let h = OpenProcess(windows_sys::Win32::System::Threading::PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            windows_sys::Win32::System::Threading::TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

pub fn start_explorer() {
    let op = wide("open");
    let exe = wide("explorer.exe");
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            null_mut(),
            op.as_ptr(),
            exe.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

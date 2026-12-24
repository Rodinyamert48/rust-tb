//! Gorev cubuklarini ve pencere durumlarini (maximize, tam ekran) bulur.

use core::ffi::c_void;
use core::ptr::null_mut;

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::OpenProcess;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::util::{from_wide, wide};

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
    if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && IsZoomed(hwnd) != 0 && !is_cloaked(hwnd) {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let cls = class_name(hwnd);
        if ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == 0 && cls != "Progman" && cls != "WorkerW" {
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
            let v = &mut *(lparam as *mut Vec<HMONITOR>);
            if !mon.is_null() && !v.contains(&mon) {
                v.push(mon);
            }
        }
    }
    1
}

/// Uzerinde ekrani kaplayan (maximize) pencere bulunan monitorler.
pub fn maximized_monitors() -> Vec<HMONITOR> {
    let mut v: Vec<HMONITOR> = Vec::new();
    unsafe { EnumWindows(Some(enum_proc), &mut v as *mut _ as LPARAM) };
    v
}

/// On plandaki pencere bir monitoru tamamen kapliyorsa o monitor.
pub fn fullscreen_monitor() -> Option<HMONITOR> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || IsWindowVisible(fg) == 0 || is_cloaked(fg) {
            return None;
        }
        // Masaustu, Baslat, Alt+Tab gibi kabuk pencereleri de monitoru kaplar.
        if matches!(
            class_name(fg).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow"
                | "XamlExplorerHostIslandWindow" | "ForegroundStaging" | "MultitaskingViewFrame"
        ) {
            return None;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let m = monitor_rect(mon)?;
        let mut r: RECT = core::mem::zeroed();
        GetWindowRect(fg, &mut r);
        (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom && (IsZoomed(fg) == 0 || !has_caption(fg)))
            .then_some(mon)
    }
}

fn has_caption(h: HWND) -> bool {
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION }
}

pub fn monitor_rect(mon: HMONITOR) -> Option<RECT> {
    unsafe {
        let mut mi: MONITORINFO = core::mem::zeroed();
        mi.cbSize = core::mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(mon, &mut mi) != 0).then_some(mi.rcMonitor)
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

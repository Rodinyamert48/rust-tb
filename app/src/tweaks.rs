//! Windhawk benzeri gorev cubugu ozellestirmeleri (kayit defteri tabanli,
//! explorer'a kod enjekte etmeden).

use core::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
use windows_sys::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::util::*;

const ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const SEARCH: &str = r"Software\Microsoft\Windows\CurrentVersion\Search";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "RustTB";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tweak {
    /// 0 = sol, 1 = orta
    Alignment,
    /// 0 = gizli, 1 = simge, 2 = arama kutusu, 3 = simge ve etiket
    Search,
    /// 0 = her zaman birlestir, 1 = dolunca, 2 = asla
    Combine,
    TaskView,
    Widgets,
    AutoHide,
    ClockSeconds,
    ShowDesktop,
    Startup,
}

impl Tweak {
    fn reg(self) -> Option<(&'static str, &'static str, u32)> {
        // (anahtar, deger, varsayilan)
        Some(match self {
            Tweak::Alignment => (ADV, "TaskbarAl", 1),
            Tweak::Search => (SEARCH, "SearchboxTaskbarMode", 1),
            Tweak::Combine => (ADV, "TaskbarGlomLevel", 0),
            Tweak::TaskView => (ADV, "ShowTaskViewButton", 1),
            Tweak::Widgets => (ADV, "TaskbarDa", 1),
            Tweak::ClockSeconds => (ADV, "ShowSecondsInSystemClock", 0),
            Tweak::ShowDesktop => (ADV, "TaskbarSd", 1),
            Tweak::AutoHide | Tweak::Startup => return None,
        })
    }
}

pub fn get(t: Tweak) -> u32 {
    match t {
        Tweak::AutoHide => {
            let mut abd: APPBARDATA = unsafe { core::mem::zeroed() };
            abd.cbSize = core::mem::size_of::<APPBARDATA>() as u32;
            let s = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) } as u32;
            (s & ABS_AUTOHIDE != 0) as u32
        }
        Tweak::Startup => reg_get_string(HKEY_CURRENT_USER, RUN, RUN_NAME).is_some() as u32,
        _ => {
            let (k, v, d) = t.reg().unwrap();
            reg_get_dword(HKEY_CURRENT_USER, k, v).unwrap_or(d)
        }
    }
}

/// Ayari yazar. Hata durumunda Win32 hata kodu dondurur.
pub fn set(t: Tweak, value: u32) -> Result<(), u32> {
    match t {
        Tweak::AutoHide => {
            let mut abd: APPBARDATA = unsafe { core::mem::zeroed() };
            abd.cbSize = core::mem::size_of::<APPBARDATA>() as u32;
            abd.lParam = if value != 0 { ABS_AUTOHIDE as LPARAM } else { ABS_ALWAYSONTOP as LPARAM };
            unsafe { SHAppBarMessage(ABM_SETSTATE, &mut abd) };
            Ok(())
        }
        Tweak::Startup => {
            if value != 0 {
                let cmd = format!("\"{}\"", exe_path());
                match reg_set_string(HKEY_CURRENT_USER, RUN, RUN_NAME, &cmd) {
                    0 => Ok(()),
                    e => Err(e),
                }
            } else {
                reg_delete_value(HKEY_CURRENT_USER, RUN, RUN_NAME);
                Ok(())
            }
        }
        _ => {
            let (k, v, _) = t.reg().unwrap();
            match reg_set_dword(HKEY_CURRENT_USER, k, v, value) {
                0 => {
                    broadcast();
                    Ok(())
                }
                e => Err(e),
            }
        }
    }
}

/// Explorer'a ayarlarin degistigini bildirir.
pub fn broadcast() {
    let s = wide("TraySettings");
    unsafe {
        let mut res = 0usize;
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            s.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            200,
            &mut res,
        );
        let _ = null_mut::<u8>();
    }
}

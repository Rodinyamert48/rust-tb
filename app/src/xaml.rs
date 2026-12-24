//! Windows 11 XAML koprusu: rusttb_xaml.dll'i explorer'a yukler ve
//! kopru penceresine ayar gonderir.

use core::ptr::{null, null_mut};
use std::path::PathBuf;

use windows_sys::core::{GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::util::wide;

/// xaml/src/lib.rs icindeki CLSID ile ayni.
const CLSID_RUSTTB_TAP: GUID = GUID::from_u128(0x7d2c1f4e_8a3b_4c6d_9e21_5f0a7b3c9d20);
const BRIDGE_CLASS: &str = "RustTB_Bridge2";

#[cfg(embed_xaml)]
static EMBEDDED_DLL: &[u8] = include_bytes!(env!("RUSTTB_XAML_DLL_PATH"));

/// Explorer icinde calisan kopru pencereleri.
pub fn bridges() -> Vec<HWND> {
    let class = wide(BRIDGE_CLASS);
    let mut v = Vec::new();
    let mut prev: HWND = null_mut();
    unsafe {
        loop {
            let h = FindWindowExW(HWND_MESSAGE, prev, class.as_ptr(), null());
            if h.is_null() {
                break;
            }
            v.push(h);
            prev = h;
        }
    }
    v
}

/// Kopruye komut gonderir; her kopru icin donus degerlerini toplar
/// (kurallar icin: ust 16 bit eslesen, alt 16 bit basarili).
pub fn command(owner: HWND, code: usize, text: &str) -> Option<(u32, u32)> {
    let b = bridges();
    if b.is_empty() {
        return None;
    }
    let cd = COPYDATASTRUCT { dwData: code, cbData: text.len() as u32, lpData: text.as_ptr() as *mut _ };
    let (mut m, mut ok) = (0, 0);
    for h in b {
        let mut r = 0usize;
        unsafe { SendMessageTimeoutW(h, WM_COPYDATA, owner as WPARAM, &cd as *const _ as LPARAM, SMTO_ABORTIFHUNG, 2000, &mut r) };
        m += (r >> 16) as u32;
        ok += (r & 0xFFFF) as u32;
    }
    Some((m, ok))
}

/// DLL dosyasinin yolu: gomuluyse %LOCALAPPDATA%\RustTB altina cikarilir,
/// degilse exe'nin yanindaki rusttb_xaml.dll kullanilir.
pub fn dll_path() -> Option<PathBuf> {
    #[cfg(embed_xaml)]
    {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        let dir = base.join("RustTB");
        let _ = std::fs::create_dir_all(&dir);
        // Explorer yuklu DLL'i kilitler; bu yuzden surum + boyut ile adlandir.
        let p = dir.join(format!("rusttb_xaml-{}-{}.dll", env!("CARGO_PKG_VERSION"), EMBEDDED_DLL.len()));
        let ok = std::fs::metadata(&p).map(|m| m.len() as usize == EMBEDDED_DLL.len()).unwrap_or(false);
        if !ok {
            std::fs::write(&p, EMBEDDED_DLL).ok()?;
        }
        Some(p)
    }
    #[cfg(not(embed_xaml))]
    {
        let exe = PathBuf::from(crate::util::exe_path());
        let p = exe.parent()?.join("rusttb_xaml.dll");
        p.is_file().then_some(p)
    }
}

type InitXamlDiagEx = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;

const HRESULT_ERROR_NOT_FOUND: HRESULT = 0x8007_0490u32 as i32;
pub const E_DLL_MISSING: HRESULT = 0x8007_007Eu32 as i32; // ERROR_MOD_NOT_FOUND

/// Kopruyu ayri bir is parcaciginda explorer'a yukler; bitince `notify`
/// penceresine `msg` (wParam = HRESULT) gonderir.
pub fn inject_async(notify: HWND, msg: u32) {
    let notify = notify as usize;
    std::thread::spawn(move || {
        let hr = inject();
        unsafe {
            PostMessageW(notify as HWND, msg, hr as u32 as WPARAM, 0);
        }
    });
}

pub fn inject() -> HRESULT {
    let Some(dll) = dll_path() else { return E_DLL_MISSING };
    let tray = wide("Shell_TrayWnd");
    let mut pid = 0u32;
    unsafe {
        let h = FindWindowW(tray.as_ptr(), null());
        if h.is_null() {
            return HRESULT_ERROR_NOT_FOUND;
        }
        GetWindowThreadProcessId(h, &mut pid);
    }
    let dll_w = wide(&dll.to_string_lossy());
    let empty = wide("");
    unsafe {
        let com = CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
        let lib = wide("Windows.UI.Xaml.dll");
        let m = LoadLibraryExW(lib.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if m.is_null() {
            if com >= 0 {
                CoUninitialize();
            }
            return E_DLL_MISSING;
        }
        let mut hr = HRESULT_ERROR_NOT_FOUND;
        if let Some(f) = GetProcAddress(m, c"InitializeXamlDiagnosticsEx".as_ptr() as *const u8) {
            let f: InitXamlDiagEx = core::mem::transmute(f);
            for i in 1..=500u32 {
                let conn = wide(&format!("VisualDiagConnection{i}"));
                hr = f(conn.as_ptr(), pid, empty.as_ptr(), dll_w.as_ptr(), CLSID_RUSTTB_TAP, null());
                if hr != HRESULT_ERROR_NOT_FOUND {
                    break;
                }
            }
        }
        FreeLibrary(m);
        if com >= 0 {
            CoUninitialize();
        }
        hr
    }
}

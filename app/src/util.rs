//! Kucuk yardimcilar: genis dizeler, kayit defteri, surum bilgisi.

use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Registry::*;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub fn reg_get_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
    let key = wide(key);
    let value = wide(value);
    let mut data = 0u32;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut data as *mut u32 as *mut _,
            &mut size,
        )
    };
    (r == ERROR_SUCCESS).then_some(data)
}

pub fn reg_get_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    let key = wide(key);
    let value = wide(value);
    let mut buf = [0u16; 520];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    (r == ERROR_SUCCESS).then(|| from_wide(&buf))
}

/// Basarili olursa `ERROR_SUCCESS` (0) dondurur.
pub fn reg_set_dword(root: HKEY, key: &str, value: &str, data: u32) -> u32 {
    let key = wide(key);
    let value = wide(value);
    unsafe {
        RegSetKeyValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            REG_DWORD,
            &data as *const u32 as *const _,
            4,
        )
    }
}

pub fn reg_set_string(root: HKEY, key: &str, value: &str, data: &str) -> u32 {
    let key = wide(key);
    let value = wide(value);
    let data = wide(data);
    unsafe {
        RegSetKeyValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            REG_SZ,
            data.as_ptr() as *const _,
            (data.len() * 2) as u32,
        )
    }
}

pub fn reg_delete_value(root: HKEY, key: &str, value: &str) {
    let key = wide(key);
    let value = wide(value);
    unsafe {
        RegDeleteKeyValueW(root, key.as_ptr(), value.as_ptr());
    }
}

/// Windows yapi numarasi (orn. 22631). Windows 11 = 22000+.
pub fn windows_build() -> u32 {
    reg_get_string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|s| s.trim().parse().ok())
    .unwrap_or(0)
}

pub fn exe_path() -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    from_wide(&buf[..n as usize])
}

/// Bu islemin calisma kumesini (RAM) bosaltir. Bellek gerektiginde
/// sayfalar geri yuklenir; bosta beklerken RAM kullanimini en aza indirir.
pub fn trim_memory() {
    unsafe {
        windows_sys::Win32::System::Threading::SetProcessWorkingSetSize(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
        );
    }
}

/// Calisma kumesi (MB).
pub fn working_set_mb() -> f32 {
    use windows_sys::Win32::System::ProcessStatus::*;
    let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { core::mem::zeroed() };
    pmc.cb = core::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe {
        K32GetProcessMemoryInfo(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            &mut pmc,
            pmc.cb,
        );
    }
    pmc.WorkingSetSize as f32 / (1024.0 * 1024.0)
}

pub fn message_box(owner: HWND, text: &str, title: &str, flags: u32) -> i32 {
    let t = wide(text);
    let c = wide(title);
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(owner, t.as_ptr(), c.as_ptr(), flags) }
}

#[allow(dead_code)]
pub const NULL_STR: *const u16 = null();

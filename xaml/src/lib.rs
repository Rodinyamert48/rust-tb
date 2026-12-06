//! RustTB XAML koprusu.
//!
//! Windows 11'de gorev cubugu arka plani XAML ile cizilir ve klasik
//! `SetWindowCompositionAttribute` efektlerini ortur. Bu DLL,
//! `InitializeXamlDiagnosticsEx` ile explorer.exe icine yuklenir, gorsel
//! agacta `Taskbar.TaskbarBackground > Grid > Rectangle#BackgroundFill`
//! (ve `#BackgroundStroke`) ogelerini bulur ve `Fill` ozelliklerini seffaf
//! bir firca ile degistirir. Boylece RustTB'nin uyguladigi akrilik / bulanik /
//! seffaf efekt gorunur hale gelir.
//!
//! Ana uygulama ile iletisim, explorer'in XAML (UI) is parcaciginda olusturulan
//! mesaj-only bir pencere (`RustTB_XamlBridge`) uzerinden yapilir:
//!   WM_APP + 10: wParam = ARGB renk, lParam = bayraklar
//!                (bit0 = dolguyu degistir, bit1 = ust cizgiyi gizle)
//!
//! COM nesneleri statiktir (referans sayimi yoktur) cunku DLL explorer
//! yeniden baslayana kadar yuklu kalir.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, Ordering};
use std::cell::RefCell;

use windows_sys::core::{BOOL, BSTR, GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------------------------------------------------------------------------
// GUID'ler
// ---------------------------------------------------------------------------

/// Ana uygulama ile ayni olmali (app/src/xaml.rs).
pub const CLSID_RUSTTB_TAP: GUID = GUID::from_u128(0x7d2c1f4e_8a3b_4c6d_9e21_5f0a7b3c9d14);

const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_ICLASSFACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
const IID_IOBJECTWITHSITE: GUID = GUID::from_u128(0xfc4801a3_2ba9_11cf_a229_00aa003d7352);
const IID_IVTS_CALLBACK: GUID = GUID::from_u128(0xaa7a8931_80e4_4fec_8f3b_553f87b4966e);
const IID_IVTS_CALLBACK2: GUID = GUID::from_u128(0xbad9eb88_ae77_4397_b948_5fa2db0a19ea);
const IID_IVTS2: GUID = GUID::from_u128(0x130f5136_ec43_4f61_89c7_9801a36d2e95);
const IID_IVTS3: GUID = GUID::from_u128(0x0e79c6e0_85a0_4be8_b41a_655cf1fd19bd);

const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003u32 as i32;
const E_NOTIMPL: HRESULT = 0x8000_4001u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: HRESULT = 0x8004_0111u32 as i32;
const CLASS_E_NOAGGREGATION: HRESULT = 0x8004_0110u32 as i32;

pub const BRIDGE_CLASS: &str = "RustTB_XamlBridge";
pub const WM_BRIDGE_SET: u32 = WM_APP + 10;
const FLAG_FILL: u32 = 1;
const FLAG_STROKE: u32 = 2;

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe fn bstr_eq(b: BSTR, s: &str) -> bool {
    if b.is_null() {
        return s.is_empty();
    }
    let mut i = 0usize;
    for c in s.encode_utf16() {
        if *b.add(i) != c {
            return false;
        }
        i += 1;
    }
    *b.add(i) == 0
}

// ---------------------------------------------------------------------------
// XAML Diagnostics yapilari (xamlom.h)
// ---------------------------------------------------------------------------

type InstanceHandle = u64;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ParentChildRelation {
    parent: InstanceHandle,
    child: InstanceHandle,
    child_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SourceInfo {
    file_name: BSTR,
    line_number: u32,
    column_number: u32,
    char_position: u32,
    hash: BSTR,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VisualElement {
    handle: InstanceHandle,
    src_info: SourceInfo,
    type_name: BSTR,
    name: BSTR,
    num_children: u32,
}

type QiFn = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type RefFn = unsafe extern "system" fn(*mut c_void) -> u32;

/// IVisualTreeService + IVisualTreeService2 vtable (IVisualTreeService3 bunu genisletir).
#[repr(C)]
struct IVisualTreeService2Vtbl {
    query_interface: QiFn,
    add_ref: RefFn,
    release: RefFn,
    advise_visual_tree_change: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    unadvise_visual_tree_change: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_enums: usize,
    create_instance:
        unsafe extern "system" fn(*mut c_void, BSTR, BSTR, *mut InstanceHandle) -> HRESULT,
    get_property_values_chain: usize,
    set_property:
        unsafe extern "system" fn(*mut c_void, InstanceHandle, InstanceHandle, u32) -> HRESULT,
    clear_property: unsafe extern "system" fn(*mut c_void, InstanceHandle, u32) -> HRESULT,
    get_collection_count: usize,
    get_collection_elements: usize,
    add_child: usize,
    remove_child: usize,
    clear_children: usize,
    // IVisualTreeService2
    get_property_index:
        unsafe extern "system" fn(*mut c_void, InstanceHandle, PCWSTR, *mut u32) -> HRESULT,
    get_property: usize,
    replace_resource: usize,
    render_target_bitmap: usize,
}

/// Explorer icindeki IVisualTreeService2 (veya 3) arayuzu.
static SERVICE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

unsafe fn service() -> Option<(*mut c_void, &'static IVisualTreeService2Vtbl)> {
    let p = SERVICE.load(Ordering::Acquire);
    if p.is_null() {
        None
    } else {
        Some((p, &**(p as *mut *const IVisualTreeService2Vtbl)))
    }
}

// ---------------------------------------------------------------------------
// Statik COM nesneleri
// ---------------------------------------------------------------------------

#[repr(C)]
struct StaticCom {
    vtbl: *const c_void,
}
unsafe impl Sync for StaticCom {}

unsafe extern "system" fn static_addref(_: *mut c_void) -> u32 {
    2
}
unsafe extern "system" fn static_release(_: *mut c_void) -> u32 {
    1
}

// --- IClassFactory ---------------------------------------------------------

#[repr(C)]
struct ClassFactoryVtbl {
    query_interface: QiFn,
    add_ref: RefFn,
    release: RefFn,
    create_instance:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    lock_server: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT,
}

static FACTORY_VTBL: ClassFactoryVtbl = ClassFactoryVtbl {
    query_interface: factory_qi,
    add_ref: static_addref,
    release: static_release,
    create_instance: factory_create_instance,
    lock_server: factory_lock_server,
};
static FACTORY: StaticCom = StaticCom { vtbl: &FACTORY_VTBL as *const _ as *const c_void };

unsafe extern "system" fn factory_qi(this: *mut c_void, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    if guid_eq(&*riid, &IID_IUNKNOWN) || guid_eq(&*riid, &IID_ICLASSFACTORY) {
        *ppv = this;
        S_OK
    } else {
        *ppv = null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn factory_create_instance(
    _this: *mut c_void,
    outer: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    *ppv = null_mut();
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    tap_qi(&TAP as *const _ as *mut c_void, riid, ppv)
}

unsafe extern "system" fn factory_lock_server(_: *mut c_void, _: BOOL) -> HRESULT {
    S_OK
}

// --- IObjectWithSite (TAP) -------------------------------------------------

#[repr(C)]
struct ObjectWithSiteVtbl {
    query_interface: QiFn,
    add_ref: RefFn,
    release: RefFn,
    set_site: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_site: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

static TAP_VTBL: ObjectWithSiteVtbl = ObjectWithSiteVtbl {
    query_interface: tap_qi,
    add_ref: static_addref,
    release: static_release,
    set_site: tap_set_site,
    get_site: tap_get_site,
};
static TAP: StaticCom = StaticCom { vtbl: &TAP_VTBL as *const _ as *const c_void };

unsafe extern "system" fn tap_qi(this: *mut c_void, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    if guid_eq(&*riid, &IID_IUNKNOWN) || guid_eq(&*riid, &IID_IOBJECTWITHSITE) {
        *ppv = this;
        S_OK
    } else {
        *ppv = null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn tap_get_site(_: *mut c_void, _: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if !ppv.is_null() {
        *ppv = null_mut();
    }
    E_NOTIMPL
}

struct SendPtr(*mut c_void);
unsafe impl Send for SendPtr {}

unsafe extern "system" fn tap_set_site(_this: *mut c_void, site: *mut c_void) -> HRESULT {
    if site.is_null() {
        return S_OK;
    }
    let site_vtbl = &**(site as *mut *const IVisualTreeService2Vtbl);
    let mut svc: *mut c_void = null_mut();
    let mut hr = (site_vtbl.query_interface)(site, &IID_IVTS3, &mut svc);
    if hr < 0 || svc.is_null() {
        hr = (site_vtbl.query_interface)(site, &IID_IVTS2, &mut svc);
    }
    if hr < 0 || svc.is_null() {
        return hr;
    }
    let old = SERVICE.swap(svc, Ordering::AcqRel);
    if !old.is_null() {
        let v = &**(old as *mut *const IVisualTreeService2Vtbl);
        (v.unadvise_visual_tree_change)(old, &CALLBACK as *const _ as *mut c_void);
        (v.release)(old);
    }

    // AdviseVisualTreeChange UI is parcacigindan cagrilirsa kilitlenir;
    // bu yuzden ayri bir is parcaciginda cagiriyoruz.
    let p = SendPtr(svc);
    std::thread::spawn(move || {
        let p = p;
        let v = &**(p.0 as *mut *const IVisualTreeService2Vtbl);
        (v.advise_visual_tree_change)(p.0, &CALLBACK as *const _ as *mut c_void);
    });
    S_OK
}

// --- IVisualTreeServiceCallback2 ------------------------------------------

#[repr(C)]
struct CallbackVtbl {
    query_interface: QiFn,
    add_ref: RefFn,
    release: RefFn,
    on_visual_tree_change:
        unsafe extern "system" fn(*mut c_void, ParentChildRelation, VisualElement, i32) -> HRESULT,
    on_element_state_changed: unsafe extern "system" fn(*mut c_void, InstanceHandle, i32, PCWSTR) -> HRESULT,
}

static CALLBACK_VTBL: CallbackVtbl = CallbackVtbl {
    query_interface: callback_qi,
    add_ref: static_addref,
    release: static_release,
    on_visual_tree_change: callback_on_change,
    on_element_state_changed: callback_on_state,
};
static CALLBACK: StaticCom = StaticCom { vtbl: &CALLBACK_VTBL as *const _ as *const c_void };

unsafe extern "system" fn callback_qi(this: *mut c_void, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    let r = &*riid;
    if guid_eq(r, &IID_IUNKNOWN) || guid_eq(r, &IID_IVTS_CALLBACK) || guid_eq(r, &IID_IVTS_CALLBACK2) {
        *ppv = this;
        S_OK
    } else {
        *ppv = null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn callback_on_state(_: *mut c_void, _: InstanceHandle, _: i32, _: PCWSTR) -> HRESULT {
    S_OK
}

// ---------------------------------------------------------------------------
// Gorev cubugu ogeleri (UI is parcacigi durumu)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct State {
    bridge: HWND,
    backgrounds: Vec<InstanceHandle>,
    grids: Vec<InstanceHandle>,
    fills: Vec<InstanceHandle>,
    strokes: Vec<InstanceHandle>,
    /// Bizim degistirdigimiz (geri alinmasi gereken) ogeler.
    modified: Vec<InstanceHandle>,
    fill_prop: Option<u32>,
    brush: Option<(u32, InstanceHandle)>,
    color: u32,
    flags: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

unsafe extern "system" fn callback_on_change(
    _this: *mut c_void,
    relation: ParentChildRelation,
    element: VisualElement,
    mutation: i32,
) -> HRESULT {
    STATE.with(|s| {
        let Ok(mut st) = s.try_borrow_mut() else { return };
        ensure_bridge(&mut st);
        let h = element.handle;
        if mutation == 0 {
            // Add
            if bstr_eq(element.type_name, "Taskbar.TaskbarBackground") {
                st.backgrounds.push(h);
            } else if st.backgrounds.contains(&relation.parent) {
                st.grids.push(h);
            } else if st.grids.contains(&relation.parent)
                && bstr_eq(element.type_name, "Windows.UI.Xaml.Shapes.Rectangle")
            {
                if bstr_eq(element.name, "BackgroundFill") {
                    st.fills.push(h);
                    apply_one(&mut st, h, false);
                } else if bstr_eq(element.name, "BackgroundStroke") {
                    st.strokes.push(h);
                    apply_one(&mut st, h, true);
                }
            }
        } else {
            // Remove
            st.backgrounds.retain(|&x| x != h);
            st.grids.retain(|&x| x != h);
            st.fills.retain(|&x| x != h);
            st.strokes.retain(|&x| x != h);
            st.modified.retain(|&x| x != h);
        }
    });
    S_OK
}

unsafe fn fill_prop(st: &mut State, h: InstanceHandle) -> Option<u32> {
    if st.fill_prop.is_none() {
        let (svc, v) = service()?;
        let name = wide("Fill");
        let mut idx = 0u32;
        if (v.get_property_index)(svc, h, name.as_ptr(), &mut idx) >= 0 {
            st.fill_prop = Some(idx);
        }
    }
    st.fill_prop
}

unsafe fn brush(st: &mut State) -> Option<InstanceHandle> {
    if let Some((c, b)) = st.brush {
        if c == st.color {
            return Some(b);
        }
    }
    let (svc, v) = service()?;
    let ty = wide("Windows.UI.Xaml.Media.SolidColorBrush");
    let candidates = [format!("#{:08X}", st.color), String::from("Transparent")];
    for val in candidates.iter() {
        let val = wide(val);
        let bty = windows_sys::Win32::Foundation::SysAllocString(ty.as_ptr());
        let bval = windows_sys::Win32::Foundation::SysAllocString(val.as_ptr());
        let mut handle: InstanceHandle = 0;
        let hr = (v.create_instance)(svc, bty, bval, &mut handle);
        windows_sys::Win32::Foundation::SysFreeString(bty);
        windows_sys::Win32::Foundation::SysFreeString(bval);
        if hr >= 0 && handle != 0 {
            st.brush = Some((st.color, handle));
            return Some(handle);
        }
    }
    None
}

unsafe fn apply_one(st: &mut State, h: InstanceHandle, is_stroke: bool) {
    let want = if is_stroke { st.flags & FLAG_STROKE != 0 } else { st.flags & FLAG_FILL != 0 };
    let Some(prop) = fill_prop(st, h) else { return };
    let Some((svc, v)) = service() else { return };
    if want {
        // Ust cizgi her zaman tamamen seffaf; dolgu kullanicinin rengiyle.
        let saved = st.color;
        if is_stroke {
            st.color = 0;
        }
        let b = brush(st);
        st.color = saved;
        if let Some(b) = b {
            if (v.set_property)(svc, h, b, prop) >= 0 && !st.modified.contains(&h) {
                st.modified.push(h);
            }
        }
    } else if st.modified.contains(&h) {
        (v.clear_property)(svc, h, prop);
        st.modified.retain(|&x| x != h);
    }
}

unsafe fn apply_all(st: &mut State) {
    let fills = st.fills.clone();
    let strokes = st.strokes.clone();
    for h in fills {
        apply_one(st, h, false);
    }
    for h in strokes {
        apply_one(st, h, true);
    }
}

// ---------------------------------------------------------------------------
// Kopru penceresi
// ---------------------------------------------------------------------------

unsafe fn ensure_bridge(st: &mut State) {
    if !st.bridge.is_null() {
        return;
    }
    let hinst = GetModuleHandleW(null());
    let class = wide(BRIDGE_CLASS);
    let wc = WNDCLASSEXW {
        cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(bridge_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
        hIconSm: null_mut(),
    };
    RegisterClassExW(&wc); // zaten kayitliysa hata verir, sorun degil
    st.bridge = CreateWindowExW(
        0,
        class.as_ptr(),
        class.as_ptr(),
        0,
        0,
        0,
        0,
        0,
        HWND_MESSAGE,
        null_mut(),
        hinst,
        null(),
    );
}

unsafe extern "system" fn bridge_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_BRIDGE_SET {
        STATE.with(|s| {
            if let Ok(mut st) = s.try_borrow_mut() {
                st.color = wparam as u32;
                st.flags = lparam as u32;
                apply_all(&mut st);
            }
        });
        return 1;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------------------
// DLL girisleri
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(rclsid: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if ppv.is_null() || rclsid.is_null() || riid.is_null() {
        return E_POINTER;
    }
    *ppv = null_mut();
    if !guid_eq(&*rclsid, &CLSID_RUSTTB_TAP) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    factory_qi(&FACTORY as *const _ as *mut c_void, riid, ppv)
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

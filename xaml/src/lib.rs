//! RustTB XAML koprusu: explorer.exe icinde calisan kucuk stil motoru.
//!
//! `InitializeXamlDiagnosticsEx` ile yuklenir, gorev cubugunun gorsel agacini
//! izler ve ana uygulamanin gonderdigi kurallari (secici -> ozellik = deger)
//! uygular. Iletisim WM_COPYDATA ile `RustTB_Bridge2` mesaj penceresinden:
//!   1: kurallar (UTF-8, satir basina `secici \t ozellik \t deger`)
//!      donus: (eslesen << 16) | basarili
//!   2: agaci dosyaya yaz (veri = dosya yolu)
//!   3: ozellikleri dosyaya ekle (veri = `dosya \t secici`)
//! COM nesneleri statiktir; DLL explorer kapanana kadar yuklu kalir.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, Ordering};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write as _;

use windows_sys::core::{BOOL, BSTR, GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------------------------------------------------------------------------
// GUID'ler
// ---------------------------------------------------------------------------

/// Ana uygulama ile ayni olmali (app/src/xaml.rs).
pub const CLSID_RUSTTB_TAP: GUID = GUID::from_u128(0x7d2c1f4e_8a3b_4c6d_9e21_5f0a7b3c9d20);

const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_ICLASSFACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
const IID_IOBJECTWITHSITE: GUID = GUID::from_u128(0xfc4801a3_2ba9_11cf_a229_00aa003d7352);
const IID_IVTS_CALLBACK: GUID = GUID::from_u128(0xaa7a8931_80e4_4fec_8f3b_553f87b4966e);
const IID_IVTS_CALLBACK2: GUID = GUID::from_u128(0xbad9eb88_ae77_4397_b948_5fa2db0a19ea);
const IID_IXAMLDIAG: GUID = GUID::from_u128(0x18c9e2b6_3f43_4116_9f2b_ff935d7770d2);
const IID_IVTS2: GUID = GUID::from_u128(0x130f5136_ec43_4f61_89c7_9801a36d2e95);
const IID_IVTS3: GUID = GUID::from_u128(0x0e79c6e0_85a0_4be8_b41a_655cf1fd19bd);

const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003u32 as i32;
const E_NOTIMPL: HRESULT = 0x8000_4001u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: HRESULT = 0x8004_0111u32 as i32;
const CLASS_E_NOAGGREGATION: HRESULT = 0x8004_0110u32 as i32;

pub const BRIDGE_CLASS: &str = "RustTB_Bridge2";
const WM_PROCESS: u32 = WM_APP + 11;

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe fn bstr(b: BSTR) -> String {
    if b.is_null() {
        return String::new();
    }
    let n = (0..).take_while(|&i| *b.add(i) != 0).count();
    String::from_utf16_lossy(core::slice::from_raw_parts(b, n))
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

#[repr(C)]
pub struct PropertyChainSource {
    handle: InstanceHandle,
    target_type: BSTR,
    name: BSTR,
    source: i32,
    src_info: SourceInfo,
}

#[repr(C)]
pub struct PropertyChainValue {
    index: u32,
    type_name: BSTR,
    declaring_type: BSTR,
    value_type: BSTR,
    item_type: BSTR,
    value: BSTR,
    overridden: BOOL,
    metadata_bits: i64,
    property_name: BSTR,
    property_chain_index: u32,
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
    get_property_values_chain: unsafe extern "system" fn(
        *mut c_void,
        InstanceHandle,
        *mut u32,
        *mut *mut PropertyChainSource,
        *mut u32,
        *mut *mut PropertyChainValue,
    ) -> HRESULT,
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
    get_property: unsafe extern "system" fn(*mut c_void, InstanceHandle, u32, *mut InstanceHandle) -> HRESULT,
    replace_resource: usize,
    render_target_bitmap: usize,
}

/// IXamlDiagnostics vtable'inin kullandigimiz bolumu.
#[repr(C)]
struct IXamlDiagnosticsVtbl {
    query_interface: QiFn,
    add_ref: RefFn,
    release: RefFn,
    get_dispatcher: usize,
    get_ui_layer: usize,
    get_application: usize,
    get_iinspectable_from_handle: unsafe extern "system" fn(*mut c_void, InstanceHandle, *mut *mut c_void) -> HRESULT,
    get_handle_from_iinspectable: usize,
    hit_test: usize,
    register_instance: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut InstanceHandle) -> HRESULT,
}

static DIAG: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Eski deger nesnesi. Ozellik degisince Explorer'da baska referansi
/// kalmayabilir; yasatmak icin COM referansini biz tutariz.
struct Held(*mut c_void);

impl Held {
    unsafe fn from_handle(h: InstanceHandle) -> Option<Held> {
        let d = DIAG.load(Ordering::Acquire);
        if d.is_null() {
            return None;
        }
        let v = &**(d as *mut *const IXamlDiagnosticsVtbl);
        let mut p = null_mut();
        ((v.get_iinspectable_from_handle)(d, h, &mut p) >= 0 && !p.is_null()).then_some(Held(p))
    }
    unsafe fn handle(&self) -> Option<InstanceHandle> {
        let d = DIAG.load(Ordering::Acquire);
        let v = &**(d as *mut *const IXamlDiagnosticsVtbl);
        let mut h = 0;
        ((v.register_instance)(d, self.0, &mut h) >= 0).then_some(h)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        unsafe { ((**(self.0 as *mut *const IXamlDiagnosticsVtbl)).release)(self.0) };
    }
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
    let mut diag = null_mut();
    if (site_vtbl.query_interface)(site, &IID_IXAMLDIAG, &mut diag) >= 0 {
        DIAG.store(diag, Ordering::Release);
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
// Stil motoru (her XAML is parcacigi icin ayri durum)
// ---------------------------------------------------------------------------

struct Node {
    parent: InstanceHandle,
    ty: String,
    name: String,
}

#[derive(Clone, PartialEq)]
struct Part {
    ty: String,
    name: String,
}

#[derive(Clone, PartialEq)]
struct Rule {
    /// Son parca ogenin kendisi, oncekiler sirayla atalaridir.
    sel: Vec<Part>,
    prop: String,
    val: String,
}

fn parse_sel(s: &str) -> Vec<Part> {
    s.split('>')
        .map(|p| {
            let (t, n) = p.trim().split_once('#').unwrap_or((p.trim(), ""));
            Part { ty: t.into(), name: n.into() }
        })
        .collect()
}

fn parse_rules(s: &str) -> Vec<Rule> {
    s.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Rule {
                sel: parse_sel(f.next()?),
                prop: f.next()?.into(),
                val: f.next()?.into(),
            })
        })
        .collect()
}

fn part_ok(p: &Part, n: &Node) -> bool {
    (p.ty == "*" || n.ty == p.ty || n.ty.rsplit('.').next() == Some(p.ty.as_str())) && (p.name.is_empty() || p.name == n.name)
}

/// Bizim yazdigimiz deger; `orig` varsa eski yerel deger.
struct Applied {
    val: String,
    inst: InstanceHandle,
    orig: Option<Held>,
    /// Eski degerin metni (nesne yeniden kullanilamazsa).
    text: Option<(String, String)>,
}

#[derive(Default)]
struct State {
    nodes: HashMap<InstanceHandle, Node>,
    rules: Vec<Rule>,
    applied: HashMap<(InstanceHandle, u32), Applied>,
    /// (oge turu, ozellik) -> (dizin, deger turu)
    index: HashMap<(String, String), Option<(u32, String)>>,
    log: String,
}

enum Change {
    Add(InstanceHandle, Node),
    Remove(InstanceHandle),
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Geri cagirmada yalnizca kuyruga yazilir: XAML cagrilari yeniden
    /// girisli oldugu icin isleme kopru penceresinde yapilir.
    static PENDING: RefCell<Vec<Change>> = const { RefCell::new(Vec::new()) };
    static BRIDGE: Cell<HWND> = const { Cell::new(null_mut()) };
    /// Ana uygulama penceresi.
    static OWNER: Cell<HWND> = const { Cell::new(null_mut()) };
}

unsafe extern "system" fn callback_on_change(
    _this: *mut c_void,
    relation: ParentChildRelation,
    element: VisualElement,
    mutation: i32,
) -> HRESULT {
    let c = if mutation == 0 {
        Change::Add(
            element.handle,
            Node { parent: relation.parent, ty: bstr(element.type_name), name: bstr(element.name) },
        )
    } else {
        Change::Remove(element.handle)
    };
    let first = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        p.push(c);
        p.len() == 1
    });
    let h = bridge();
    if first {
        PostMessageW(h, WM_PROCESS, 0, 0);
    }
    S_OK
}

impl State {
    fn matches(&self, h: InstanceHandle, sel: &[Part]) -> bool {
        let Some((last, anc)) = sel.split_last() else { return false };
        let Some(mut n) = self.nodes.get(&h) else { return false };
        if !part_ok(last, n) {
            return false;
        }
        for a in anc.iter().rev() {
            loop {
                match self.nodes.get(&n.parent) {
                    Some(p) => n = p,
                    None => return false,
                }
                if part_ok(a, n) {
                    break;
                }
            }
        }
        true
    }

    unsafe fn process(&mut self) -> bool {
        let changes = PENDING.with(|p| core::mem::take(&mut *p.borrow_mut()));
        let mut added = Vec::new();
        for c in changes {
            match c {
                Change::Add(h, n) => {
                    self.nodes.insert(h, n);
                    added.push(h);
                }
                Change::Remove(h) => {
                    self.nodes.remove(&h);
                    self.applied.retain(|k, _| k.0 != h);
                }
            }
        }
        let rules = self.rules.clone();
        for r in &rules {
            for &h in &added {
                if self.matches(h, &r.sel) {
                    self.apply(h, r);
                }
            }
        }
        !added.is_empty()
    }

    /// Kurallari degistirir; artik gecerli olmayan degerleri geri alir.
    unsafe fn set_rules(&mut self, rules: Vec<Rule>) -> (u32, u32) {
        self.log.clear();
        let all: Vec<InstanceHandle> = self.nodes.keys().copied().collect();
        let (mut matched, mut ok) = (0, 0);
        let mut keep = std::collections::HashSet::new();
        for r in &rules {
            for &h in &all {
                if self.matches(h, &r.sel) {
                    matched += 1;
                    if let Some(i) = self.apply(h, r) {
                        ok += 1;
                        keep.insert((h, i));
                    }
                }
            }
        }
        let stale: Vec<_> = self.applied.keys().filter(|k| !keep.contains(*k)).copied().collect();
        for k in stale {
            self.revert(k);
        }
        self.rules = rules;
        (matched, ok)
    }

    /// Gorsel durumlar `~` kurallarinin degerini geri yazabilir; tazele.
    unsafe fn refresh(&self) {
        let Some((svc, v)) = service() else { return };
        for ((h, idx), a) in self.applied.iter().filter(|(_, a)| a.val.starts_with('~')) {
            if (v.set_property)(svc, *h, a.inst, *idx) >= 0 {
                (v.clear_property)(svc, *h, *idx);
            }
        }
    }

    unsafe fn revert(&mut self, k: (InstanceHandle, u32)) {
        let (Some(a), Some((svc, v))) = (self.applied.remove(&k), service()) else { return };
        let mut hr = match a.orig.as_ref().and_then(|o| o.handle()) {
            Some(o) => (v.set_property)(svc, k.0, o, k.1),
            None => -1,
        };
        if hr < 0 {
            if let Some((ty, val)) = &a.text {
                if let Ok(i) = create(svc, v, ty, val) {
                    hr = (v.set_property)(svc, k.0, i, k.1);
                }
            }
        }
        if hr < 0 {
            hr = (v.clear_property)(svc, k.0, k.1);
        }
        let _ = writeln!(self.log, "revert {:x}/{} orig={} text={:?} hr={hr:08x}", k.0, k.1, a.orig.is_some(), a.text);
    }

    /// `GetPropertyIndex` kisa adlari kabul etmez (E_INVALIDARG); dizini
    /// ozellik listesinden adla buluyoruz ve tur basina onbellekliyoruz.
    unsafe fn lookup(&mut self, h: InstanceHandle, prop: &str) -> Option<(u32, String)> {
        let key = (self.nodes.get(&h)?.ty.clone(), prop.to_string());
        if let Some(r) = self.index.get(&key) {
            return r.clone();
        }
        let (svc, v) = service()?;
        let mut found = None;
        let ok = chain(svc, v, h, |_, p| {
            if found.is_none() && bstr(p.property_name) == prop {
                found = Some((p.index, bstr(p.type_name)));
            }
        });
        if found.is_none() {
            let _ = writeln!(self.log, "yok: {}.{prop} (liste={ok})", key.0);
        }
        if ok {
            self.index.insert(key, found.clone());
        }
        found
    }

    unsafe fn apply(&mut self, h: InstanceHandle, r: &Rule) -> Option<u32> {
        let (idx, ty) = self.lookup(h, &r.prop)?;
        let (svc, v) = service()?;
        let k = (h, idx);
        let mut keep = None;
        if let Some(a) = self.applied.remove(&k) {
            // Explorer (tema degisimi vb.) degeri geri yazmis olabilir.
            let mut cur: InstanceHandle = 0;
            let ours = a.val.starts_with('~') || !ty.ends_with("Brush") || (v.get_property)(svc, h, idx, &mut cur) < 0 || cur == a.inst;
            if ours && a.val == r.val {
                self.applied.insert(k, a);
                return Some(idx);
            }
            if ours {
                keep = Some((a.orig, a.text));
            }
        }
        // `~deger`: yaz ve hemen temizle; oge degeri ust ogeden devralmaya baslar.
        let (val, inherit) = r.val.strip_prefix('~').map_or((r.val.as_str(), false), |v| (v, true));
        let inst = match self.make(svc, v, &ty, val) {
            Ok(i) => i,
            Err(hr) => {
                let _ = writeln!(self.log, "create {ty}={} hr={hr:08x}", r.val);
                if let Some((orig, text)) = keep {
                    self.applied.insert(k, Applied { val: String::new(), inst: 0, orig, text });
                }
                return None;
            }
        };
        let (orig, text) = keep.unwrap_or_else(|| local_value(svc, v, h, idx));
        let mut hr = (v.set_property)(svc, h, inst, idx);
        if inherit && hr >= 0 {
            hr = (v.clear_property)(svc, h, idx);
        }
        let _ = writeln!(self.log, "set {:x} {}={} hr={hr:08x} orig={}", h, r.prop, r.val, orig.is_some());
        if hr < 0 {
            return None;
        }
        self.applied.insert(k, Applied { val: r.val.clone(), inst, orig, text });
        Some(idx)
    }

    /// Deger nesnesi olusturur. `@Tur;Ozellik=Deger;...` bilesik nesnedir.
    unsafe fn make(&mut self, svc: Svc, v: &IVisualTreeService2Vtbl, ty: &str, val: &str) -> Result<InstanceHandle, HRESULT> {
        let Some(spec) = val.strip_prefix('@') else {
            let ty = if ty.ends_with(".Brush") { "Windows.UI.Xaml.Media.SolidColorBrush" } else { ty };
            return create(svc, v, ty, val);
        };
        let mut parts = spec.split(';');
        let obj = create(svc, v, parts.next().unwrap_or(""), "")?;
        for p in parts {
            let Some((name, value)) = p.split_once('=') else { continue };
            let mut found = None;
            let ok = chain(svc, v, obj, |_, p| {
                if bstr(p.property_name) == name {
                    found = Some((p.index, bstr(p.type_name)));
                }
            });
            let hr = match &found {
                Some((i, t)) => create(svc, v, if t.contains("IReference`1<Double>") { "Windows.Foundation.Double" } else { t }, value).map_or_else(|e| e, |x| (v.set_property)(svc, obj, x, *i)),
                None => -1,
            };
            let _ = writeln!(self.log, "  make {name}={value} liste={ok} {found:?} hr={hr:08x}");
        }
        Ok(obj)
    }

    fn dump(&self, path: &str) {
        let mut kids: HashMap<InstanceHandle, Vec<InstanceHandle>> = HashMap::new();
        let mut roots = Vec::new();
        for (&h, n) in &self.nodes {
            if self.nodes.contains_key(&n.parent) {
                kids.entry(n.parent).or_default().push(h);
            } else {
                roots.push(h);
            }
        }
        let mut out = format!("== thread {:?} nodes={}\n", std::thread::current().id(), self.nodes.len());
        let mut stack: Vec<(InstanceHandle, usize)> = roots.into_iter().map(|h| (h, 0)).collect();
        while let Some((h, d)) = stack.pop() {
            let n = &self.nodes[&h];
            let _ = writeln!(out, "{}{}#{}", " ".repeat(d), n.ty, n.name);
            for &k in kids.get(&h).into_iter().flatten() {
                stack.push((k, d + 1));
            }
        }
        out.push_str(&self.log);
        append(path, &out);
    }

    unsafe fn dump_props(&self, path: &str, sel: &str) {
        let sel = parse_sel(sel);
        let Some((svc, v)) = service() else { return };
        for &h in self.nodes.keys() {
            if !self.matches(h, &sel) {
                continue;
            }
            let mut out = format!("== {}#{}\n", self.nodes[&h].ty, self.nodes[&h].name);
            chain(svc, v, h, |s, p| {
                let _ = writeln!(
                    out,
                    "  {} [{}] = {} ({}) src={} bits={:x}",
                    bstr(p.property_name),
                    bstr(p.type_name),
                    bstr(p.value),
                    bstr(p.value_type),
                    s.get(p.property_chain_index as usize).map_or(-1, |s| s.source),
                    p.metadata_bits
                );
            });
            append(path, &out);
        }
    }
}

fn append(path: &str, s: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(s.as_bytes());
    }
}

type Svc = *mut c_void;

unsafe fn chain(svc: Svc, v: &IVisualTreeService2Vtbl, h: InstanceHandle, mut f: impl FnMut(&[PropertyChainSource], &PropertyChainValue)) -> bool {
    let (mut ns, mut np) = (0u32, 0u32);
    let (mut s, mut p) = (null_mut(), null_mut());
    if (v.get_property_values_chain)(svc, h, &mut ns, &mut s, &mut np, &mut p) < 0 || s.is_null() || p.is_null() {
        return false;
    }
    let src = core::slice::from_raw_parts(s, ns as usize);
    for x in core::slice::from_raw_parts(p, np as usize) {
        f(src, x);
        for b in [x.type_name, x.declaring_type, x.value_type, x.item_type, x.value, x.property_name] {
            SysFreeString(b);
        }
    }
    for x in src {
        for b in [x.target_type, x.name, x.src_info.file_name, x.src_info.hash] {
            SysFreeString(b);
        }
    }
    CoTaskMemFree(s as _);
    CoTaskMemFree(p as _);
    true
}

unsafe fn create(svc: Svc, v: &IVisualTreeService2Vtbl, ty: &str, val: &str) -> Result<InstanceHandle, HRESULT> {
    let bty = SysAllocString(wide(ty).as_ptr());
    // Deger almayan turlerde (orn. AcrylicBrush) metin NULL olmali.
    let bval = if val.is_empty() { null() } else { SysAllocString(wide(val).as_ptr()) };
    let mut inst: InstanceHandle = 0;
    let hr = (v.create_instance)(svc, bty, bval, &mut inst);
    SysFreeString(bty);
    SysFreeString(bval);
    if hr < 0 {
        Err(hr)
    } else {
        Ok(inst)
    }
}

/// Ozelligin yerel (kodla/XAML'de yazilmis) degeri: nesne ve (tur, metin).
unsafe fn local_value(svc: Svc, v: &IVisualTreeService2Vtbl, h: InstanceHandle, idx: u32) -> (Option<Held>, Option<(String, String)>) {
    let mut text = None;
    let mut local = false;
    chain(svc, v, h, |s, p| {
        if p.index == idx && p.overridden == 0 && s.get(p.property_chain_index as usize).is_some_and(|s| s.source == 4) {
            local = true;
            if p.metadata_bits & 1 == 0 {
                text = Some((bstr(p.type_name), bstr(p.value)));
            }
        }
    });
    let mut val = 0;
    if !local || (v.get_property)(svc, h, idx, &mut val) < 0 || val == 0 {
        return (None, text);
    }
    (Held::from_handle(val), text)
}

// ---------------------------------------------------------------------------
// Kopru penceresi
// ---------------------------------------------------------------------------

unsafe fn bridge() -> HWND {
    let h = BRIDGE.with(|b| b.get());
    if !h.is_null() {
        return h;
    }
    let hinst = GetModuleHandleW(null());
    let class = wide(BRIDGE_CLASS);
    let mut wc: WNDCLASSEXW = core::mem::zeroed();
    wc.cbSize = core::mem::size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(bridge_proc);
    wc.hInstance = hinst;
    wc.lpszClassName = class.as_ptr();
    RegisterClassExW(&wc); // ikinci is parcaciginda "zaten var" hatasi normaldir
    let h = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), hinst, null());
    BRIDGE.with(|b| b.set(h));
    h
}

unsafe extern "system" fn bridge_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_TIMER {
        // Uygulama coktu/sonlandirildi: gorev cubugunu eski haline dondur.
        let app = OWNER.with(|o| o.get());
        let gone = IsWindow(app) == 0;
        if gone {
            KillTimer(hwnd, 1);
        }
        STATE.with(|s| {
            if let Ok(mut st) = s.try_borrow_mut() {
                if gone {
                    st.set_rules(Vec::new());
                } else {
                    st.refresh();
                }
            }
        });
        return 0;
    }
    if msg != WM_PROCESS && msg != WM_COPYDATA {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    STATE.with(|s| {
        let Ok(mut st) = s.try_borrow_mut() else {
            if msg == WM_PROCESS {
                PostMessageW(hwnd, WM_PROCESS, 0, 0);
            }
            return 0;
        };
        // Kural uygulamak sablon genisletip yeni oge ekleyebilir.
        for _ in 0..8 {
            if !st.process() {
                break;
            }
        }
        if msg == WM_PROCESS {
            return 0;
        }
        if wparam != 0 {
            OWNER.with(|o| o.set(wparam as HWND));
            SetTimer(hwnd, 1, 2000, None);
        }
        let cd = &*(lparam as *const COPYDATASTRUCT);
        if cd.lpData.is_null() {
            return 0;
        }
        let data = core::slice::from_raw_parts(cd.lpData as *const u8, cd.cbData as usize);
        let Ok(text) = core::str::from_utf8(data) else { return 0 };
        match cd.dwData {
            1 => {
                let (m, ok) = st.set_rules(parse_rules(text));
                ((m << 16) | (ok & 0xFFFF)) as LRESULT
            }
            2 => {
                st.dump(text);
                1
            }
            3 => {
                if let Some((p, sel)) = text.split_once('\t') {
                    st.dump_props(p, sel);
                }
                1
            }
            _ => 0,
        }
    })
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

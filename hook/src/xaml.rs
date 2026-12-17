//! Connects to XAML Diagnostics, through which Windows reports every element in the taskbar's visual tree.
use crate::*;
use core::{mem::ManuallyDrop, sync::atomic::AtomicPtr};
use std::{
    thread::{sleep, Builder},
    time::{Duration, Instant},
};

const CLSID_TAP: Guid = Guid(0x2B6E54D1, 0x8C0F, 0x4E37, [0xA5, 0x12, 0x9D, 0x3F, 0x60, 0xC4, 0x7B, 0x18]);
const IID_UNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_CLASS_FACTORY: Guid = Guid(1, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_OBJECT_WITH_SITE: Guid = Guid(0xFC4801A3, 0x2BA9, 0x11CF, [0xA2, 0x29, 0x00, 0xAA, 0x00, 0x3D, 0x73, 0x52]);
const IID_XAML_DIAGNOSTICS: Guid = Guid(0x18C9E2B6, 0x3F43, 0x4116, [0x9F, 0x2B, 0xFF, 0x93, 0x5D, 0x77, 0x70, 0xD2]);
const IID_VISUAL_TREE_SERVICE: Guid = Guid(0xA593B11A, 0xD17F, 0x48BB, [0x8F, 0x66, 0x83, 0x91, 0x07, 0x31, 0xC8, 0xA5]);
const IID_CALLBACK: Guid = Guid(0xAA7A8931, 0x80E4, 0x4FEC, [0x8F, 0x3B, 0x55, 0x3F, 0x87, 0xB4, 0x96, 0x6E]);
const IID_CALLBACK2: Guid = Guid(0xBAD9EB88, 0xAE77, 0x4397, [0xB9, 0x48, 0x5F, 0xA2, 0xDB, 0x0A, 0x19, 0xEA]);
const IID_VISUAL_TREE_HELPER: Guid = Guid(0xE75758C4, 0xD25D, 0x4B1D, [0x97, 0x1F, 0x59, 0x6F, 0x17, 0xF1, 0x2B, 0xAA]);

/// This DLL's module handle and the entry to XAML Diagnostics. Both stay until Explorer exits.
static MODULE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static DIAGNOSTICS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// A pointer that may be handed to another thread.
struct SendPtr(*mut c_void);
unsafe impl Send for SendPtr {}

pub fn connect(module: Handle) {
    MODULE.store(module, SeqCst);
    reconnect();
}

/// Starts connecting unless it is already under way or done.
pub fn reconnect() {
    if MODULE.load(SeqCst).is_null() {
        return;
    }
    let claim = |from: Phase| PHASE.compare_exchange(from as u8, Phase::Connecting as u8, SeqCst, SeqCst).is_ok();
    if claim(Phase::Idle) || claim(Phase::Failed) {
        let started = Builder::new().stack_size(128 * 1024).spawn(|| unsafe {
            let hr = run();
            if hr < 0 {
                fail(hr);
            }
        });
        if started.is_err() {
            fail(E_FAIL);
        }
    }
}

fn fail(hr: Hresult) {
    LAST_ERROR.store(hr, SeqCst);
    PHASE.store(Phase::Failed as u8, SeqCst);
}

type InitializeFn = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, Guid, *const u16) -> Hresult;

unsafe fn run() -> Hresult {
    // On a second attempt XAML Diagnostics may already be there. Then only the subscription is missing.
    let existing = DIAGNOSTICS.load(SeqCst);
    if !existing.is_null() {
        return subscribe(existing);
    }

    let mut path = [0u16; 1024];
    let len = GetModuleFileNameW(MODULE.load(SeqCst), path.as_mut_ptr(), path.len() as u32) as usize;
    if len == 0 || len >= path.len() {
        return E_FAIL;
    }
    let xaml = LoadLibraryExW(w!("Windows.UI.Xaml.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    if xaml.is_null() {
        return E_FAIL;
    }
    let address = GetProcAddress(xaml, c"InitializeXamlDiagnosticsEx".as_ptr().cast());
    if address.is_null() {
        return E_FAIL;
    }
    let initialize: InitializeFn = transmute::<*const c_void, InitializeFn>(address);

    // Right after sign-in the tree often does not exist yet. Ask frequently at first, then less often.
    let begin = Instant::now();
    let mut number = 1u32;
    loop {
        let name: Vec<u16> = "VisualDiagConnection".encode_utf16().chain(number.to_string().encode_utf16()).chain([0]).collect();
        // Windows allows this only once per thread, so every attempt gets its own.
        let attempt = Builder::new().stack_size(256 * 1024).spawn(move || unsafe {
            initialize(name.as_ptr(), GetCurrentProcessId(), null_mut(), path.as_ptr(), CLSID_TAP, null_mut())
        });
        let hr = attempt.ok().and_then(|t| t.join().ok()).unwrap_or(E_FAIL);
        if hr >= 0 {
            break;
        }
        let elapsed = begin.elapsed();
        if elapsed > Duration::from_secs(60) {
            return hr;
        }
        number += 1;
        sleep(Duration::from_millis(if elapsed < Duration::from_secs(5) { 100 } else { 500 }));
    }

    // `SetSite` does the rest. If it never comes, another program probably uses the interface already.
    for _ in 0..100 {
        if PHASE.load(SeqCst) != Phase::Connecting as u8 {
            return S_OK;
        }
        sleep(Duration::from_millis(100));
    }
    HR_TIMEOUT
}

/// Subscribes to tree changes. Must not run on the UI thread, or both would wait for each other.
unsafe fn subscribe(diagnostics: *mut c_void) -> Hresult {
    CoInitializeEx(null_mut(), COINIT_MULTITHREADED);
    let Some(diagnostics) = Com::from_raw(diagnostics).map(ManuallyDrop::new) else { return E_POINTER };
    let Some(service) = diagnostics.query(&IID_VISUAL_TREE_SERVICE) else { return E_NOINTERFACE };
    let f: unsafe extern "system" fn(*mut c_void, *const c_void) -> Hresult = transmute(service.method(3));
    let hr = f(service.as_ptr(), object(&CALLBACK));
    if hr >= 0 {
        PHASE.store(Phase::Ready as u8, SeqCst);
    }
    hr
}

// --- COM objects ----------------------------------------------------------------------------------------
// All three objects are static and live as long as the pinned DLL, so the reference count is constant.

#[repr(C)]
struct Object<T: 'static>(&'static T);

fn object<T>(o: &'static Object<T>) -> *const c_void {
    (o as *const Object<T>).cast()
}

unsafe extern "system" fn constant_count(_: *mut c_void) -> u32 {
    1
}

unsafe fn provide(iid: *const Guid, out: *mut *mut c_void, supported: &[Guid], this: *mut c_void) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    let hit = supported.contains(&*iid);
    *out = if hit { this } else { null_mut() };
    if hit { S_OK } else { E_NOINTERFACE }
}

type QueryFn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult;
type CountFn = unsafe extern "system" fn(*mut c_void) -> u32;

/// The three methods of IUnknown every virtual table starts with.
#[repr(C)]
struct Unknown {
    query: QueryFn,
    add_ref: CountFn,
    release: CountFn,
}

impl Unknown {
    const fn new(query: QueryFn) -> Self {
        Self { query, add_ref: constant_count, release: constant_count }
    }
}

#[repr(C)]
struct FactoryTable {
    base: Unknown,
    create: unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, *mut *mut c_void) -> Hresult,
    lock: unsafe extern "system" fn(*mut c_void, i32) -> Hresult,
}
static FACTORY: Object<FactoryTable> =
    Object(&FactoryTable { base: Unknown::new(factory_query), create: factory_create, lock: factory_lock });

unsafe extern "system" fn factory_query(this: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    provide(iid, out, &[IID_UNKNOWN, IID_CLASS_FACTORY], this)
}
unsafe extern "system" fn factory_create(_: *mut c_void, outer: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    provide(iid, out, &[IID_UNKNOWN, IID_OBJECT_WITH_SITE], object(&SITE) as *mut c_void)
}
unsafe extern "system" fn factory_lock(_: *mut c_void, _: i32) -> Hresult {
    S_OK
}

#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(class: *const Guid, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    if class.is_null() || *class != CLSID_TAP {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    provide(iid, out, &[IID_UNKNOWN, IID_CLASS_FACTORY], object(&FACTORY) as *mut c_void)
}

#[repr(C)]
struct SiteTable {
    base: Unknown,
    set: unsafe extern "system" fn(*mut c_void, *mut c_void) -> Hresult,
    get: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult,
}
static SITE: Object<SiteTable> = Object(&SiteTable { base: Unknown::new(site_query), set: site_set, get: site_get });

unsafe extern "system" fn site_query(this: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    provide(iid, out, &[IID_UNKNOWN, IID_OBJECT_WITH_SITE], this)
}

/// Windows hands over XAML Diagnostics here.
unsafe extern "system" fn site_set(_: *mut c_void, site: *mut c_void) -> Hresult {
    let Some(site) = Com::from_raw(site).map(ManuallyDrop::new) else { return S_OK };
    let Some(diagnostics) = site.query(&IID_XAML_DIAGNOSTICS) else { return E_NOINTERFACE };
    if DIAGNOSTICS.compare_exchange(null_mut(), diagnostics.as_ptr(), SeqCst, SeqCst).is_err() {
        return E_ILLEGAL_METHOD_CALL;
    }
    let pointer = SendPtr(ManuallyDrop::new(diagnostics).as_ptr());
    let started = Builder::new().stack_size(256 * 1024).spawn(move || unsafe {
        let pointer = pointer;
        let hr = subscribe(pointer.0);
        if hr < 0 {
            fail(hr);
        }
    });
    if started.is_err() {
        fail(E_FAIL);
    }
    S_OK
}
unsafe extern "system" fn site_get(_: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    let Some(diagnostics) = Com::from_raw(DIAGNOSTICS.load(SeqCst)).map(ManuallyDrop::new) else { return E_FAIL };
    let Some(result) = diagnostics.query(&*iid) else { return E_NOINTERFACE };
    *out = ManuallyDrop::new(result).as_ptr();
    S_OK
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Relation {
    parent: u64,
    child: u64,
    index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Element {
    id: u64,
    file: *mut u16,
    line: u32,
    column: u32,
    position: u32,
    hash: *mut u16,
    class: *mut u16,
    name: *mut u16,
    children: u32,
}

const ADDED: i32 = 0;
const REMOVED: i32 = 1;

#[repr(C)]
struct CallbackTable {
    base: Unknown,
    tree: unsafe extern "system" fn(*mut c_void, Relation, Element, i32) -> Hresult,
    state: unsafe extern "system" fn(*mut c_void, u64, i32, *const u16) -> Hresult,
}
static CALLBACK: Object<CallbackTable> =
    Object(&CallbackTable { base: Unknown::new(callback_query), tree: tree_changed, state: state_changed });

unsafe extern "system" fn callback_query(this: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> Hresult {
    provide(iid, out, &[IID_UNKNOWN, IID_CALLBACK, IID_CALLBACK2], this)
}
unsafe extern "system" fn state_changed(_: *mut c_void, _: u64, _: i32, _: *const u16) -> Hresult {
    S_OK
}

/// Called for every element in Explorer, so the common case has to return immediately.
unsafe extern "system" fn tree_changed(_: *mut c_void, relation: Relation, element: Element, change: i32) -> Hresult {
    match change {
        ADDED => {
            let name = bstr(element.name);
            let is_fill = equals(name, "BackgroundFill");
            if (is_fill || equals(name, "BackgroundStroke")) && equals(bstr(element.class), "Windows.UI.Xaml.Shapes.Rectangle") {
                inspect(relation.parent, element.id, is_fill);
            }
        }
        REMOVED => surface_removed(element.id),
        _ => {}
    }
    // We own these strings.
    for text in [element.file, element.hash, element.class, element.name] {
        SysFreeString(text);
    }
    S_OK
}

unsafe fn bstr<'a>(text: *const u16) -> &'a [u16] {
    if text.is_null() { &[] } else { core::slice::from_raw_parts(text, SysStringLen(text) as usize) }
}

unsafe fn inspect(parent: u64, id: u64, is_fill: bool) {
    let Some(combase) = Combase::load() else { return };
    let Some(parent) = from_id(parent) else { return };
    if belongs_to_taskbar(&combase, parent) {
        if let Some(element) = from_id(id).and_then(|e| e.query(&IID_UI_ELEMENT)) {
            surface_added(id, element, is_fill);
        }
    }
}

unsafe fn from_id(id: u64) -> Option<Com> {
    let diagnostics = ManuallyDrop::new(Com::from_raw(DIAGNOSTICS.load(SeqCst))?);
    let f: unsafe extern "system" fn(*mut c_void, u64, *mut *mut c_void) -> Hresult = transmute(diagnostics.method(6));
    let mut out = null_mut();
    if f(diagnostics.as_ptr(), id, &mut out) < 0 {
        return None;
    }
    Com::from_raw(out)
}

/// Walks up from the element. The window preview flyouts contain surfaces of the same name and stay untouched.
unsafe fn belongs_to_taskbar(combase: &Combase, start: Com) -> bool {
    const CLASS: [u16; 39] = ascii_to_utf16("Windows.UI.Xaml.Media.VisualTreeHelper");
    let Some(helper) = combase.factory(&CLASS, &IID_VISUAL_TREE_HELPER) else { return false };
    let parent_of: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> Hresult = transmute(helper.method(12));
    let mut current = start;
    for _ in 0..32 {
        if let Some(element) = current.query(&IID_FRAMEWORK_ELEMENT) {
            let verdict = combase.with_name(&element, |name| {
                if equals(name, "TaskbarFrame") {
                    Some(true)
                } else if equals(name, "HoverFlyoutBackgroundControl") {
                    Some(false)
                } else {
                    None
                }
            });
            if let Some(Some(verdict)) = verdict {
                return verdict;
            }
        }
        let Some(object) = current.query(&IID_DEPENDENCY_OBJECT) else { return false };
        let mut out = null_mut();
        if parent_of(helper.as_ptr(), object.as_ptr(), &mut out) < 0 {
            return false;
        }
        let Some(parent) = Com::from_raw(out) else { return false };
        current = parent;
    }
    false
}

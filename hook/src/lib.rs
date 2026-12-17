//! Runs inside Explorer and controls the opacity of the taskbar background.
//!
//! Two rules for this crate: it must never panic (that would take Explorer down), and it must not hold
//! a lock while calling into XAML (XAML calls back into us).
#![allow(non_snake_case, clippy::missing_safety_doc)]

mod xaml;

use core::{ffi::c_void, mem::transmute, ptr::null_mut};
use shared::{win::*, winrt::*, *};
use std::sync::{
    atomic::{AtomicI32, AtomicIsize, AtomicU64, AtomicU8, Ordering::SeqCst},
    Mutex, MutexGuard, OnceLock,
};

/// The packed `Look`. 0 means disabled.
static LOOK: AtomicIsize = AtomicIsize::new(0);
static PHASE: AtomicU8 = AtomicU8::new(Phase::Idle as u8);
static LAST_ERROR: AtomicI32 = AtomicI32::new(0);
/// When a surface was changed for the first time (FILETIME).
static APPLIED_AT: AtomicU64 = AtomicU64::new(0);
static SURFACES: Mutex<Vec<Surface>> = Mutex::new(Vec::new());

#[derive(Clone)]
struct Surface {
    id: u64,
    element: Com,
    original: f64,
    is_fill: bool,
}

// The elements are only touched on the UI thread. The list itself is protected by the mutex.
unsafe impl Send for Surface {}

fn surfaces() -> MutexGuard<'static, Vec<Surface>> {
    SURFACES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn look() -> Look {
    Look::unpack(LOOK.load(SeqCst))
}

/// Window hook. Installed only for a moment, to bring the DLL into Explorer and start it there.
#[no_mangle]
pub unsafe extern "system" fn invisibar_hook(code: i32, w: usize, l: isize) -> isize {
    if code >= 0 && l != 0 {
        let call = &*(l as *const CwpStruct);
        if call.message == control_message() && call.wparam == START {
            start(call.window, call.lparam);
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

unsafe fn start(taskbar: Hwnd, look: isize) {
    // Without pinning, Windows would unload the DLL together with the hook.
    let mut module = null_mut();
    let flags = GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS;
    if GetModuleHandleExW(flags, invisibar_hook as *const u16, &mut module) == 0 {
        return;
    }
    LOOK.store(look, SeqCst);
    adopt_window(taskbar);
    xaml::connect(module);
}

type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;
type SetSubclass = unsafe extern "system" fn(Hwnd, SubclassProc, usize, usize) -> i32;
type RemoveSubclass = unsafe extern "system" fn(Hwnd, SubclassProc, usize) -> i32;
type CallNext = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

struct Comctl {
    set: SetSubclass,
    remove: RemoveSubclass,
    next: CallNext,
}

/// Uses the comctl32 that Explorer has loaded anyway instead of pulling in a second version.
fn comctl() -> Option<&'static Comctl> {
    static TABLE: OnceLock<Option<Comctl>> = OnceLock::new();
    TABLE
        .get_or_init(|| unsafe {
            let mut module = GetModuleHandleW(w!("comctl32.dll"));
            if module.is_null() {
                module = LoadLibraryExW(w!("comctl32.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            }
            if module.is_null() {
                return None;
            }
            let set = GetProcAddress(module, c"SetWindowSubclass".as_ptr().cast());
            let remove = GetProcAddress(module, c"RemoveWindowSubclass".as_ptr().cast());
            let next = GetProcAddress(module, c"DefSubclassProc".as_ptr().cast());
            if set.is_null() || remove.is_null() || next.is_null() {
                return None;
            }
            Some(Comctl {
                set: transmute::<*const c_void, SetSubclass>(set),
                remove: transmute::<*const c_void, RemoveSubclass>(remove),
                next: transmute::<*const c_void, CallNext>(next),
            })
        })
        .as_ref()
}

const SUBCLASS: usize = 0x4956;

/// Must run on the window's thread. Calling it repeatedly is harmless.
unsafe fn adopt_window(window: Hwnd) {
    if let Some(c) = comctl() {
        (c.set)(window, taskbar_proc, SUBCLASS, 0);
    }
}

/// Also adopts the taskbars of further monitors if they belong to the current thread.
unsafe fn adopt_secondary_taskbars() {
    unsafe extern "system" fn check(window: Hwnd, _: isize) -> i32 {
        let mut name = [0u16; 32];
        let len = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
        if equals(name.get(..len).unwrap_or(&[]), "Shell_SecondaryTrayWnd") {
            adopt_window(window);
        }
        1
    }
    EnumThreadWindows(GetCurrentThreadId(), check, 0);
}

unsafe extern "system" fn taskbar_proc(window: Hwnd, message: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
    if message == control_message() {
        return command(window, w, l) as isize;
    }
    let Some(c) = comctl() else {
        return DefWindowProcW(window, message, w, l);
    };
    match message {
        // Paint the window behind the XAML content black. The compositor shows black with alpha 0 as
        // transparent, while leftovers of older content would shine through as bright boxes.
        WM_PAINT if look().enabled => {
            let mut rect = Rect::default();
            let dc = GetDCEx(window, null_mut(), DCX_WINDOW | DCX_CACHE);
            if !dc.is_null() {
                if GetClientRect(window, &mut rect) != 0 {
                    FillRect(dc, &rect, GetStockObject(BLACK_BRUSH));
                }
                ReleaseDC(window, dc);
            }
        }
        WM_NCDESTROY => {
            (c.remove)(window, taskbar_proc, SUBCLASS);
        }
        _ => {}
    }
    (c.next)(window, message, w, l)
}

unsafe fn command(window: Hwnd, command: usize, argument: isize) -> usize {
    match command {
        START | APPLY => {
            LOOK.store(argument, SeqCst);
            // Copy first, release the lock, then call into XAML.
            let copy = surfaces().clone();
            for surface in &copy {
                update(surface);
            }
            InvalidateRect(window, null_mut(), 1);
            if look().enabled {
                xaml::reconnect();
            }
        }
        ERROR => return LAST_ERROR.load(SeqCst) as u32 as usize,
        SINCE => return APPLIED_AT.load(SeqCst) as usize,
        _ => {}
    }
    let taskbars = surfaces().iter().filter(|s| s.is_fill).count() as u16;
    Reply { phase: Phase::from(PHASE.load(SeqCst)), taskbars, enabled: look().enabled }.pack()
}

unsafe fn update(surface: &Surface) {
    let look = look();
    let target = if surface.is_fill { look.fill(surface.original) } else { look.line(surface.original) };
    let hr = set_opacity(&surface.element, target);
    if hr < 0 {
        LAST_ERROR.store(hr, SeqCst);
    } else if look.enabled && APPLIED_AT.load(SeqCst) == 0 {
        let mut now = 0;
        GetSystemTimeAsFileTime(&mut now);
        APPLIED_AT.store(now, SeqCst);
    }
}

/// A background surface of a taskbar has appeared.
unsafe fn surface_added(id: u64, element: Com, is_fill: bool) {
    let surface = Surface { id, original: opacity(&element).unwrap_or(1.0), element, is_fill };
    update(&surface);
    adopt_secondary_taskbars();
    let mut list = surfaces();
    if !list.iter().any(|s| s.id == id) {
        list.push(surface);
    }
}

fn surface_removed(id: u64) {
    // Release the element after the lock, because releasing can call into XAML.
    let removed = {
        let mut list = surfaces();
        list.iter().position(|s| s.id == id).map(|i| list.swap_remove(i))
    };
    drop(removed);
}

/// Compares UTF-16 with an ASCII string.
fn equals(a: &[u16], b: &str) -> bool {
    a.len() == b.len() && a.iter().zip(b.bytes()).all(|(x, y)| *x == y as u16)
}

#[cfg(test)]
mod tests {
    use super::equals;

    #[test]
    fn text_comparison() {
        let text: Vec<u16> = "TaskbarFrame".encode_utf16().collect();
        assert!(equals(&text, "TaskbarFrame"));
        assert!(!equals(&text, "TaskbarFram"));
        assert!(!equals(&text, "taskbarFrame"));
        assert!(!equals(&[], "x"));
    }
}

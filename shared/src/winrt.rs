//! The bare minimum of COM and WinRT: a reference-counted pointer and a few functions from combase.dll.
use crate::{w, win::*};
use core::{ffi::c_void, mem::transmute, ptr::null_mut};

pub const IID_UI_ELEMENT: Guid = Guid(0x676D0BE9, 0xB65C, 0x41C6, [0xBA, 0x40, 0x58, 0xCF, 0x87, 0xF2, 0x01, 0xC1]);
pub const IID_FRAMEWORK_ELEMENT: Guid = Guid(0xA391D09B, 0x4A99, 0x4B7C, [0x9D, 0x8D, 0x6F, 0xA5, 0xD0, 0x1F, 0x6F, 0xBF]);
pub const IID_DEPENDENCY_OBJECT: Guid = Guid(0x5C526665, 0xF60E, 0x4912, [0xAF, 0x59, 0x5F, 0xE0, 0x68, 0x0F, 0x08, 0x9D]);

/// Owns exactly one reference to a COM object. Never null.
pub struct Com(*mut c_void);

impl Com {
    /// Takes over an existing reference.
    pub unsafe fn from_raw(pointer: *mut c_void) -> Option<Self> {
        // Not `then_some`: that would build `Self` even for null and release it when dropped.
        if pointer.is_null() { None } else { Some(Self(pointer)) }
    }

    pub fn as_ptr(&self) -> *mut c_void {
        self.0
    }

    /// Address of the method at `slot` in the virtual table.
    pub unsafe fn method(&self, slot: usize) -> *const c_void {
        *(*(self.0 as *const *const *const c_void)).add(slot)
    }

    pub unsafe fn query(&self, iid: &Guid) -> Option<Com> {
        let f: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult = transmute(self.method(0));
        let mut out = null_mut();
        if f(self.0, iid, &mut out) < 0 {
            return None;
        }
        Com::from_raw(out)
    }
}

impl Clone for Com {
    fn clone(&self) -> Self {
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 = transmute(self.method(1));
            f(self.0);
        }
        Com(self.0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 = transmute(self.method(2));
            f(self.0);
        }
    }
}

/// Reads `IUIElement.Opacity`.
pub unsafe fn opacity(element: &Com) -> Option<f64> {
    let f: unsafe extern "system" fn(*mut c_void, *mut f64) -> Hresult = transmute(element.method(9));
    let mut value = 0.0;
    if f(element.as_ptr(), &mut value) < 0 { None } else { Some(value) }
}

/// Writes `IUIElement.Opacity`.
pub unsafe fn set_opacity(element: &Com, value: f64) -> Hresult {
    let f: unsafe extern "system" fn(*mut c_void, f64) -> Hresult = transmute(element.method(10));
    f(element.as_ptr(), value)
}

#[repr(C)]
struct StringHeader([u64; 3]);

type StringReferenceFn = unsafe extern "system" fn(*const u16, u32, *mut StringHeader, *mut *mut c_void) -> Hresult;
type StringBufferFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> *const u16;
type StringDeleteFn = unsafe extern "system" fn(*mut c_void) -> Hresult;
type FactoryFn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult;

/// Functions from combase.dll, loaded by hand because the GNU toolchain ships no import library for it.
#[derive(Clone, Copy)]
pub struct Combase {
    string_reference: StringReferenceFn,
    string_buffer: StringBufferFn,
    string_delete: StringDeleteFn,
    factory: FactoryFn,
}

impl Combase {
    pub unsafe fn load() -> Option<Self> {
        let module = LoadLibraryExW(w!("combase.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return None;
        }
        let get = |name: &'static core::ffi::CStr| {
            let address = GetProcAddress(module, name.as_ptr().cast());
            if address.is_null() { None } else { Some(address) }
        };
        Some(Self {
            string_reference: transmute::<*const c_void, StringReferenceFn>(get(c"WindowsCreateStringReference")?),
            string_buffer: transmute::<*const c_void, StringBufferFn>(get(c"WindowsGetStringRawBuffer")?),
            string_delete: transmute::<*const c_void, StringDeleteFn>(get(c"WindowsDeleteString")?),
            factory: transmute::<*const c_void, FactoryFn>(get(c"RoGetActivationFactory")?),
        })
    }

    /// Calls `f` with an HSTRING that is only valid during the call. `text` must end with 0.
    pub unsafe fn with_string<R>(&self, text: &[u16], f: impl FnOnce(*mut c_void) -> R) -> Option<R> {
        let len = text.len().checked_sub(1)?;
        let mut header = StringHeader([0; 3]);
        let mut hstring = null_mut();
        if (self.string_reference)(text.as_ptr(), len as u32, &mut header, &mut hstring) < 0 {
            return None;
        }
        Some(f(hstring))
    }

    pub unsafe fn factory(&self, class: &[u16], iid: &Guid) -> Option<Com> {
        let mut out = null_mut();
        let hr = self.with_string(class, |name| (self.factory)(name, iid, &mut out))?;
        if hr < 0 {
            return None;
        }
        Com::from_raw(out)
    }

    /// Evaluates `IFrameworkElement.Name` with `f`.
    pub unsafe fn with_name<R>(&self, element: &Com, f: impl FnOnce(&[u16]) -> R) -> Option<R> {
        let get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult = transmute(element.method(33));
        let mut hstring = null_mut();
        if get(element.as_ptr(), &mut hstring) < 0 {
            return None;
        }
        let mut len = 0;
        let buffer = (self.string_buffer)(hstring, &mut len);
        let result = f(if buffer.is_null() { &[] } else { core::slice::from_raw_parts(buffer, len as usize) });
        (self.string_delete)(hstring);
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_is_none_and_not_released() {
        assert!(unsafe { Com::from_raw(null_mut()) }.is_none());
    }
}

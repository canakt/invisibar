//! Settings live in the registry under HKEY_CURRENT_USER\Software\Invisibar.
use crate::sys::*;
use shared::{w, Look};
use std::ptr::null_mut;

pub const DEFAULT: Look = Look { enabled: true, opacity: 0, hide_line: true };

const KEY: fn() -> *const u16 = || w!("Software\\Invisibar");

pub fn load() -> Look {
    Look {
        enabled: read(w!("Enabled")).map_or(DEFAULT.enabled, |v| v != 0),
        opacity: read(w!("Opacity")).map_or(DEFAULT.opacity, |v| v.min(100) as u8),
        hide_line: read(w!("HideLine")).map_or(DEFAULT.hide_line, |v| v != 0),
    }
}

pub fn save(look: Look) {
    write(w!("Enabled"), look.enabled as u32);
    write(w!("Opacity"), look.opacity as u32);
    write(w!("HideLine"), look.hide_line as u32);
}

fn read(name: *const u16) -> Option<u32> {
    read_dword(KEY(), name)
}

pub fn read_dword(key: *const u16, name: *const u16) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let code = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, null_mut(), (&raw mut value).cast(), &mut size) };
    if code == 0 { Some(value) } else { None }
}

fn write(name: *const u16, value: u32) {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, KEY(), name, REG_DWORD, (&raw const value).cast(), 4) };
}

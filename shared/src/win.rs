//! The Win32 functions needed by both the app and the DLL. UI-only functions live in the app.
use core::ffi::c_void;

pub type Hwnd = *mut c_void;
pub type Handle = *mut c_void;
pub type Hresult = i32;
pub type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;
pub type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;
pub type EnumProc = unsafe extern "system" fn(Hwnd, isize) -> i32;

pub const S_OK: Hresult = 0;
pub const E_NOINTERFACE: Hresult = 0x8000_4002_u32 as i32;
pub const E_POINTER: Hresult = 0x8000_4003_u32 as i32;
pub const E_FAIL: Hresult = 0x8000_4005_u32 as i32;
pub const E_ILLEGAL_METHOD_CALL: Hresult = 0x8000_000E_u32 as i32;
pub const CLASS_E_NOAGGREGATION: Hresult = 0x8004_0110_u32 as i32;
pub const CLASS_E_CLASSNOTAVAILABLE: Hresult = 0x8004_0111_u32 as i32;
pub const HR_TIMEOUT: Hresult = 0x8007_05B4_u32 as i32;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_TIMER: u32 = 0x0113;
pub const WH_CALLWNDPROC: i32 = 4;
pub const SMTO_NORMAL: u32 = 0;
pub const DCX_WINDOW: u32 = 0x1;
pub const DCX_CACHE: u32 = 0x2;
pub const BLACK_BRUSH: i32 = 4;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_EX_TOOLWINDOW: u32 = 0x80;
pub const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
pub const GET_MODULE_HANDLE_EX_FLAG_PIN: u32 = 0x1;
pub const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x4;
pub const COINIT_APARTMENTTHREADED: u32 = 2;
pub const COINIT_MULTITHREADED: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct CwpStruct {
    pub lparam: isize,
    pub wparam: usize,
    pub message: u32,
    pub window: Hwnd,
}

#[repr(C)]
pub struct WndClassW {
    pub style: u32,
    pub proc: WndProc,
    pub class_extra: i32,
    pub window_extra: i32,
    pub module: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: *const u16,
    pub name: *const u16,
}

#[repr(C)]
pub struct Msg {
    pub window: Hwnd,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub point: [i32; 2],
    pub private: u32,
}

impl Msg {
    pub const fn empty() -> Self {
        Self { window: core::ptr::null_mut(), message: 0, wparam: 0, lparam: 0, time: 0, point: [0; 2], private: 0 }
    }
}

#[link(name = "kernel32")]
extern "system" {
    pub fn FreeLibrary(module: Handle) -> i32;
    pub fn GetCurrentProcessId() -> u32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn GetLastError() -> u32;
    pub fn GetModuleFileNameW(module: Handle, buffer: *mut u16, len: u32) -> u32;
    pub fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut Handle) -> i32;
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
    pub fn GetProcAddress(module: Handle, name: *const u8) -> *const c_void;
    pub fn GetSystemTimeAsFileTime(time: *mut u64);
    pub fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    pub fn LoadLibraryW(name: *const u16) -> Handle;
}

#[link(name = "user32")]
extern "system" {
    pub fn CallNextHookEx(hook: Handle, code: i32, w: usize, l: isize) -> isize;
    pub fn CreateWindowExW(
        ex_style: u32, class: *const u16, title: *const u16, style: u32,
        x: i32, y: i32, width: i32, height: i32,
        parent: Hwnd, menu: Handle, module: Handle, param: *const c_void,
    ) -> Hwnd;
    pub fn DefWindowProcW(window: Hwnd, message: u32, w: usize, l: isize) -> isize;
    pub fn DestroyWindow(window: Hwnd) -> i32;
    pub fn DispatchMessageW(message: *const Msg) -> isize;
    pub fn EnumThreadWindows(thread: u32, callback: EnumProc, l: isize) -> i32;
    pub fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    pub fn FindWindowExW(parent: Hwnd, after: Hwnd, class: *const u16, title: *const u16) -> Hwnd;
    pub fn GetClassNameW(window: Hwnd, buffer: *mut u16, len: i32) -> i32;
    pub fn GetClientRect(window: Hwnd, rect: *mut Rect) -> i32;
    pub fn GetDCEx(window: Hwnd, region: Handle, flags: u32) -> Handle;
    pub fn GetMessageW(message: *mut Msg, window: Hwnd, min: u32, max: u32) -> i32;
    pub fn GetWindowThreadProcessId(window: Hwnd, pid: *mut u32) -> u32;
    pub fn InvalidateRect(window: Hwnd, rect: *const Rect, erase: i32) -> i32;
    pub fn KillTimer(window: Hwnd, id: usize) -> i32;
    pub fn PostMessageW(window: Hwnd, message: u32, w: usize, l: isize) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn RegisterClassW(class: *const WndClassW) -> u16;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn ReleaseDC(window: Hwnd, dc: Handle) -> i32;
    pub fn SendMessageTimeoutW(
        window: Hwnd, message: u32, w: usize, l: isize, flags: u32, timeout: u32, answer: *mut usize,
    ) -> isize;
    pub fn SetTimer(window: Hwnd, id: usize, ms: u32, callback: *const c_void) -> usize;
    pub fn SetWindowPos(window: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    pub fn SetWindowsHookExW(kind: i32, proc: HookProc, module: Handle, thread: u32) -> Handle;
    pub fn ShowWindow(window: Hwnd, command: i32) -> i32;
    pub fn TranslateMessage(message: *const Msg) -> i32;
    pub fn UnhookWindowsHookEx(hook: Handle) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn GetStockObject(which: i32) -> Handle;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(reserved: *const c_void, kind: u32) -> Hresult;
}

#[link(name = "oleaut32")]
extern "system" {
    pub fn SysFreeString(text: *mut u16);
    pub fn SysStringLen(text: *const u16) -> u32;
}

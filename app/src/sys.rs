//! Win32 declarations only the app needs.
use shared::win::{Guid, Handle, Hwnd, Msg, Rect};
use std::ffi::c_void;

pub const PROCESS_TERMINATE: u32 = 0x0001;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const SYNCHRONIZE: u32 = 0x0010_0000;
pub const ERROR_ALREADY_EXISTS: u32 = 183;
pub const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
pub const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;

pub const HKEY_CURRENT_USER: Handle = 0xFFFF_FFFF_8000_0001_usize as Handle;
pub const RRF_RT_REG_DWORD: u32 = 0x10;
pub const REG_DWORD: u32 = 4;

pub const WM_USER: u32 = 0x0400;
pub const WM_APP: u32 = 0x8000;
pub const IMAGE_ICON: u32 = 1;
pub const SM_CXSMICON: i32 = 49;
pub const SM_CXICON: i32 = 11;

#[repr(C)]
pub struct NotifyIconDataW {
    pub size: u32,
    pub window: Hwnd,
    pub id: u32,
    pub flags: u32,
    pub message: u32,
    pub icon: Handle,
    pub tip: [u16; 128],
    pub state: u32,
    pub state_mask: u32,
    pub info: [u16; 256],
    pub version: u32,
    pub info_title: [u16; 64],
    pub info_flags: u32,
    pub guid: Guid,
    pub balloon_icon: Handle,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct MonitorInfo {
    pub size: u32,
    pub monitor: Rect,
    pub work: Rect,
    pub flags: u32,
}

#[repr(C)]
pub struct PaintStruct {
    pub dc: Handle,
    pub erase: i32,
    pub rect: Rect,
    pub restore: i32,
    pub update: i32,
    pub reserved: [u8; 32],
}

#[repr(C)]
pub struct NmHdr {
    pub window: Hwnd,
    pub id: usize,
    pub code: i32,
}

#[repr(C)]
pub struct NmCustomDraw {
    pub header: NmHdr,
    pub stage: u32,
    pub dc: Handle,
    pub rect: Rect,
    pub item: usize,
    pub state: u32,
    pub param: isize,
}

#[repr(C)]
pub struct HighContrastW {
    pub size: u32,
    pub flags: u32,
    pub scheme: *const u16,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn AttachConsole(pid: u32) -> i32;
    pub fn CloseHandle(handle: Handle) -> i32;
    pub fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> Handle;
    pub fn GetProcessTimes(process: Handle, start: *mut u64, end: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    pub fn GetStdHandle(which: u32) -> Handle;
    pub fn GetUserDefaultUILanguage() -> u16;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    pub fn QueryFullProcessImageNameW(process: Handle, flags: u32, buffer: *mut u16, len: *mut u32) -> i32;
    pub fn TerminateProcess(process: Handle, code: u32) -> i32;
    pub fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegGetValueW(
        root: Handle, key: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32,
    ) -> i32;
    pub fn RegSetKeyValueW(root: Handle, key: *const u16, name: *const u16, kind: u32, data: *const c_void, size: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(command: u32, data: *const NotifyIconDataW) -> i32;
}

#[link(name = "user32")]
extern "system" {
    pub fn AdjustWindowRectExForDpi(rect: *mut Rect, style: u32, menu: i32, ex_style: u32, dpi: u32) -> i32;
    pub fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    pub fn BeginPaint(window: Hwnd, paint: *mut PaintStruct) -> Handle;
    pub fn CreatePopupMenu() -> Handle;
    pub fn DestroyIcon(icon: Handle) -> i32;
    pub fn DestroyMenu(menu: Handle) -> i32;
    pub fn DrawIconEx(dc: Handle, x: i32, y: i32, icon: Handle, w: i32, h: i32, step: u32, brush: Handle, flags: u32) -> i32;
    pub fn DrawTextW(dc: Handle, text: *const u16, len: i32, rect: *mut Rect, flags: u32) -> i32;
    pub fn EnableWindow(window: Hwnd, enable: i32) -> i32;
    pub fn EndPaint(window: Hwnd, paint: *const PaintStruct) -> i32;
    pub fn GetCursorPos(point: *mut Point) -> i32;
    pub fn GetDpiForWindow(window: Hwnd) -> u32;
    pub fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> i32;
    pub fn GetSysColor(index: i32) -> u32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
    pub fn IsDialogMessageW(window: Hwnd, message: *const Msg) -> i32;
    pub fn IsWindowEnabled(window: Hwnd) -> i32;
    pub fn LoadCursorW(module: Handle, name: *const u16) -> Handle;
    pub fn LoadImageW(module: Handle, name: *const u16, kind: u32, w: i32, h: i32, flags: u32) -> Handle;
    pub fn MonitorFromPoint(point: Point, flags: u32) -> Handle;
    pub fn SendMessageW(window: Hwnd, message: u32, w: usize, l: isize) -> isize;
    pub fn SetForegroundWindow(window: Hwnd) -> i32;
    pub fn SetMenuDefaultItem(menu: Handle, item: u32, by_position: u32) -> i32;
    pub fn SetWindowLongPtrW(window: Hwnd, index: i32, value: isize) -> isize;
    pub fn SetWindowTextW(window: Hwnd, text: *const u16) -> i32;
    pub fn SystemParametersInfoW(action: u32, w: u32, data: *mut c_void, flags: u32) -> i32;
    pub fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, reserved: i32, window: Hwnd, rect: *const Rect) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn BitBlt(to: Handle, x: i32, y: i32, w: i32, h: i32, from: Handle, sx: i32, sy: i32, mode: u32) -> i32;
    pub fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
    pub fn CreateCompatibleDC(dc: Handle) -> Handle;
    pub fn CreateFontW(
        height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32,
        strikeout: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch: u32, face: *const u16,
    ) -> Handle;
    pub fn CreateSolidBrush(color: u32) -> Handle;
    pub fn DeleteDC(dc: Handle) -> i32;
    pub fn DeleteObject(object: Handle) -> i32;
    pub fn SelectObject(dc: Handle, object: Handle) -> Handle;
    pub fn SetBkColor(dc: Handle, color: u32) -> u32;
    pub fn SetBkMode(dc: Handle, mode: i32) -> i32;
    pub fn SetDCBrushColor(dc: Handle, color: u32) -> u32;
    pub fn SetTextColor(dc: Handle, color: u32) -> u32;
}

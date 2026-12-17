//! Finds the taskbar and brings the DLL into Explorer.
use crate::sys::*;
use shared::{win::*, *};
use std::{ffi::c_void, mem::transmute, path::Path, ptr::null_mut};

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    DllMissing,
    HookRefused(u32),
    NoAnswer,
}

/// Explorer's taskbar. Other windows using the same class name are skipped.
pub fn taskbar() -> Option<Hwnd> {
    let mut window = null_mut();
    loop {
        window = unsafe { FindWindowExW(null_mut(), window, w!("Shell_TrayWnd"), null_mut()) };
        if window.is_null() {
            return None;
        }
        if with_process(window, is_explorer).unwrap_or(false) {
            return Some(window);
        }
    }
}

pub fn process_id(window: Hwnd) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// When the window's process was started (FILETIME).
pub fn process_start(window: Hwnd) -> Option<u64> {
    with_process(window, |process| unsafe {
        let (mut start, mut a, mut b, mut c) = (0, 0, 0, 0);
        if GetProcessTimes(process, &mut start, &mut a, &mut b, &mut c) != 0 { Some(start) } else { None }
    })?
}

fn with_process<R>(window: Hwnd, f: impl FnOnce(Handle) -> R) -> Option<R> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id(window));
        if process.is_null() {
            return None;
        }
        let result = f(process);
        CloseHandle(process);
        Some(result)
    }
}

fn is_explorer(process: Handle) -> bool {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) };
    ok != 0 && is_explorer_path(&String::from_utf16_lossy(&path[..len as usize]), &windows_folder())
}

pub fn windows_folder() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
}

fn is_explorer_path(path: &str, windows: &str) -> bool {
    path.eq_ignore_ascii_case(&format!(r"{}\explorer.exe", windows.trim_end_matches('\\')))
}

/// Applies the look. If the DLL is already in Explorer, a message is enough.
pub fn ensure(taskbar: Hwnd, look: Look) -> Result<(), Failure> {
    if apply(taskbar, look).is_some() {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|_| Failure::DllMissing)?;
    inject(taskbar, &exe.with_file_name("invisibar_hook.dll"), look)
}

/// Hooks the DLL into the window's thread and starts it there.
pub fn inject(taskbar: Hwnd, dll: &Path, look: Look) -> Result<(), Failure> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let module = LoadLibraryW(path.as_ptr());
        if module.is_null() {
            return Err(Failure::DllMissing);
        }
        let result = hook(taskbar, module, look);
        FreeLibrary(module);
        result
    }
}

unsafe fn hook(taskbar: Hwnd, module: Handle, look: Look) -> Result<(), Failure> {
    let proc = GetProcAddress(module, c"invisibar_hook".as_ptr().cast());
    if proc.is_null() {
        return Err(Failure::DllMissing);
    }
    let thread = GetWindowThreadProcessId(taskbar, null_mut());
    let hook = SetWindowsHookExW(WH_CALLWNDPROC, transmute::<*const c_void, HookProc>(proc), module, thread);
    if hook.is_null() {
        return Err(Failure::HookRefused(GetLastError()));
    }
    // Explorer can be busy for several seconds during sign-in.
    ask(taskbar, START, look.pack(), 15_000);
    UnhookWindowsHookEx(hook);
    state(taskbar).map(|_| ()).ok_or(Failure::NoAnswer)
}

#[cfg(test)]
mod tests {
    use super::is_explorer_path;

    #[test]
    fn only_the_real_explorer() {
        assert!(is_explorer_path(r"C:\Windows\explorer.exe", r"C:\Windows"));
        assert!(is_explorer_path(r"C:\WINDOWS\Explorer.EXE", r"C:\Windows\"));
        assert!(!is_explorer_path(r"C:\Tools\explorer.exe", r"C:\Windows"));
        assert!(!is_explorer_path(r"C:\Windows\System32\explorer.exe", r"C:\Windows"));
        assert!(!is_explorer_path("", r"C:\Windows"));
    }
}

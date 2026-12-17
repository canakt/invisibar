//! The resident part: a tray icon and a message loop that sleeps until something happens.
//! The settings window runs as a separate process, so its memory is gone as soon as it is closed.
use crate::{guard::CrashGuard, inject, settings, sys::*, text::text, ui, wide};
use shared::{win::*, *};
use std::{
    cell::RefCell,
    mem::{size_of, transmute, zeroed},
    process::Command,
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    time::{Duration, Instant},
};

/// Sent by the settings window after it has saved a change.
pub const RELOAD: u32 = WM_APP + 2;
const TRAY: u32 = WM_APP + 1;
const RETRY: usize = 1;
const RETRY_TRAY: usize = 2;

const MENU_SETTINGS: usize = 1;
const MENU_TOGGLE: usize = 2;
const MENU_QUIT: usize = 3;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static ATTEMPTS: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static GUARD: RefCell<CrashGuard> = RefCell::default();
}

pub fn window() -> Option<Hwnd> {
    let window = unsafe { FindWindowExW(null_mut(), null_mut(), w!("Invisibar.Watcher"), null_mut()) };
    if window.is_null() { None } else { Some(window) }
}

pub fn open_settings() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).arg("--settings").spawn();
    }
}

/// Runs until the user quits. A second instance ends immediately.
pub fn run() -> i32 {
    unsafe {
        let mutex = CreateMutexW(null_mut(), 1, w!("Local\\Invisibar.Watcher"));
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return 0;
        }
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let module = GetModuleHandleW(null_mut());
        let class = WndClassW {
            style: 0,
            proc: window_proc,
            class_extra: 0,
            window_extra: 0,
            module,
            icon: null_mut(),
            cursor: null_mut(),
            background: null_mut(),
            menu: null_mut(),
            name: w!("Invisibar.Watcher"),
        };
        RegisterClassW(&class);
        // A real top-level window that is never shown, because message-only windows miss broadcasts.
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW, class.name, class.name, WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), module, null_mut(),
        );
        if window.is_null() {
            return 1;
        }

        // Look for the taskbar only now: if it is created later, it announces itself to the window.
        refresh(window);
        add_tray_icon(window);

        let mut message = Msg::empty();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        0
    }
}

/// Restores the taskbar and ends all Invisibar processes. Used by `--quit` and the installer.
pub fn quit_everything() -> i32 {
    // Talk to the DLL directly, so this works even if the watcher is gone.
    restore();
    for window in [window(), ui::window()].into_iter().flatten() {
        unsafe {
            let process = OpenProcess(SYNCHRONIZE, 0, inject::process_id(window));
            PostMessageW(window, WM_CLOSE, 0, 0);
            if !process.is_null() {
                WaitForSingleObject(process, 5000);
                CloseHandle(process);
            }
        }
    }
    0
}

fn restore() {
    if let Some(taskbar) = inject::taskbar() {
        apply(taskbar, Look { enabled: false, ..settings::DEFAULT });
    }
}

/// Ends Explorer, which Windows then restarts by itself.
pub fn restart_explorer() {
    let Some(taskbar) = inject::taskbar() else { return };
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, 0, inject::process_id(taskbar));
        if process.is_null() {
            return;
        }
        TerminateProcess(process, 0);
        WaitForSingleObject(process, 5000);
        CloseHandle(process);
    }
    let begin = Instant::now();
    while inject::taskbar().is_none() {
        std::thread::sleep(Duration::from_millis(200));
        if begin.elapsed() > Duration::from_secs(5) {
            let _ = Command::new(format!(r"{}\explorer.exe", inject::windows_folder())).spawn();
            return;
        }
    }
}

unsafe fn refresh(window: Hwnd) {
    let look = settings::load();
    let Some(taskbar) = inject::taskbar() else { return };
    if !look.enabled {
        // Nothing to bring into Explorer. Only tell the DLL if it is already there.
        apply(taskbar, look);
    } else if !GUARD.with_borrow_mut(|guard| guard.allows(inject::process_id(taskbar), Instant::now())) {
        settings::save(Look { enabled: false, ..look });
    } else if inject::ensure(taskbar, look).is_ok() {
        ATTEMPTS.store(0, Relaxed);
    } else if ATTEMPTS.fetch_add(1, Relaxed) < 10 {
        SetTimer(window, RETRY, 2000, null_mut());
    }
}

const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIM_SETVERSION: u32 = 4;

unsafe fn add_tray_icon(window: Hwnd) {
    // Explorer can be too busy to answer during sign-in. Without a taskbar, wait for its announcement.
    if !tray_icon(window, NIM_ADD) && inject::taskbar().is_some() {
        SetTimer(window, RETRY_TRAY, 2000, null_mut());
    }
}

unsafe fn tray_icon(window: Hwnd, command: u32) -> bool {
    const NIF_MESSAGE_ICON_TIP_SHOWTIP: u32 = 0x1 | 0x2 | 0x4 | 0x80;
    let size = GetSystemMetrics(SM_CXSMICON);
    let icon = LoadImageW(GetModuleHandleW(null_mut()), 1 as *const u16, IMAGE_ICON, size, size, 0);
    let mut data: NotifyIconDataW = zeroed();
    data.size = size_of::<NotifyIconDataW>() as u32;
    data.window = window;
    data.id = 1;
    data.flags = NIF_MESSAGE_ICON_TIP_SHOWTIP;
    data.message = TRAY;
    data.icon = icon;
    data.version = 4;
    for (to, from) in data.tip.iter_mut().zip("Invisibar".encode_utf16()) {
        *to = from;
    }
    if command == NIM_ADD {
        // An attempt that timed out may have worked after all, and adding the same icon again would fail.
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
    let done = Shell_NotifyIconW(command, &data) != 0;
    if done && command == NIM_ADD {
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
    // The shell keeps its own copy.
    DestroyIcon(icon);
    done
}

unsafe fn show_menu(window: Hwnd, x: i32, y: i32) {
    const MF_CHECKED: u32 = 0x8;
    const MF_SEPARATOR: u32 = 0x800;
    const TPM_RIGHTBUTTON_RETURNCMD_BOTTOM: u32 = 0x2 | 0x100 | 0x20;
    follow_dark_mode();
    let text = text();
    let enabled = settings::load().enabled;
    let menu = CreatePopupMenu();
    AppendMenuW(menu, 0, MENU_SETTINGS, wide(text.menu_settings).as_ptr());
    AppendMenuW(menu, if enabled { MF_CHECKED } else { 0 }, MENU_TOGGLE, wide(text.transparent).as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    AppendMenuW(menu, 0, MENU_QUIT, wide(text.menu_quit).as_ptr());
    SetMenuDefaultItem(menu, MENU_SETTINGS as u32, 0);
    // Without the foreground, the menu would not close when clicking elsewhere.
    SetForegroundWindow(window);
    let choice = TrackPopupMenu(menu, TPM_RIGHTBUTTON_RETURNCMD_BOTTOM, x, y, 0, window, null_mut());
    PostMessageW(window, 0, 0, 0);
    DestroyMenu(menu);
    match choice as usize {
        MENU_SETTINGS => open_settings(),
        MENU_TOGGLE => {
            settings::save(Look { enabled: !enabled, ..settings::load() });
            refresh(window);
            if let Some(settings_window) = ui::window() {
                PostMessageW(settings_window, RELOAD, 0, 0);
            }
        }
        MENU_QUIT => quit(window),
        _ => {}
    }
}

/// Lets the menu follow the dark mode. Windows has no documented way for this, so do nothing if it is missing.
unsafe fn follow_dark_mode() {
    const SET_PREFERRED_APP_MODE: usize = 135;
    const ALLOW_DARK: i32 = 1;
    static DONE: AtomicU32 = AtomicU32::new(0);
    if DONE.swap(1, Relaxed) == 0 {
        let module = LoadLibraryExW(w!("uxtheme.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if !module.is_null() {
            let address = GetProcAddress(module, SET_PREFERRED_APP_MODE as *const u8);
            if !address.is_null() {
                transmute::<*const std::ffi::c_void, unsafe extern "system" fn(i32) -> i32>(address)(ALLOW_DARK);
            }
        }
    }
}

unsafe fn quit(window: Hwnd) {
    restore();
    if let Some(settings_window) = ui::window() {
        PostMessageW(settings_window, WM_CLOSE, 0, 0);
    }
    DestroyWindow(window);
}

unsafe extern "system" fn window_proc(window: Hwnd, message: u32, w: usize, l: isize) -> isize {
    const WM_CONTEXTMENU: u32 = 0x7B;
    const NIN_SELECT: u32 = WM_USER;
    const NIN_KEYSELECT: u32 = WM_USER + 1;
    match message {
        TRAY => match l as u32 & 0xFFFF {
            NIN_SELECT | NIN_KEYSELECT => open_settings(),
            WM_CONTEXTMENU => show_menu(window, w as i16 as i32, (w >> 16) as i16 as i32),
            _ => {}
        },
        RELOAD => refresh(window),
        WM_TIMER => {
            KillTimer(window, w);
            if w == RETRY_TRAY {
                add_tray_icon(window);
            } else {
                refresh(window);
            }
        }
        WM_CLOSE => quit(window),
        WM_DESTROY => {
            tray_icon(window, NIM_DELETE);
            PostQuitMessage(0);
        }
        n if n != 0 && n == TASKBAR_CREATED.load(Relaxed) => {
            ATTEMPTS.store(0, Relaxed);
            refresh(window);
            add_tray_icon(window);
        }
        _ => return DefWindowProcW(window, message, w, l),
    }
    0
}

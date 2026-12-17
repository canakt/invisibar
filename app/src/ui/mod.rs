//! The settings window. It consists of real checkboxes and a real slider that are only painted differently,
//! so keyboard, screen readers and touch keep working.
mod paint;
mod theme;

use crate::{autostart, inject, settings, sys::*, text::{text, Text}, watcher, wide};
use paint::{colorref, mix, Canvas, Color, Gdiplus, CENTER, LEFT};
use shared::{win::*, *};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    mem::{size_of, transmute},
    ptr::null_mut,
};
use theme::Theme;

const CLASS: fn() -> *const u16 = || w!("Invisibar.Settings");
const POLL: usize = 1;
/// Read the autostart state after the window is visible, because asking the task scheduler takes a moment.
const LOAD_AUTOSTART: u32 = WM_APP + 3;

// Layout in device-independent pixels.
const WIDTH: i32 = 420;
const HEIGHT: i32 = 452;
const MARGIN: i32 = 20;
const CARD_WIDTH: i32 = WIDTH - 2 * MARGIN;
const CARD_HEIGHT: i32 = 64;
const SLIDER_CARD_HEIGHT: i32 = 88;
const GAP: i32 = 6;
const TOP: i32 = 92;
const SLIDER_TOP: i32 = TOP + CARD_HEIGHT + GAP;
const LINE_TOP: i32 = SLIDER_TOP + SLIDER_CARD_HEIGHT + GAP;
const AUTOSTART_TOP: i32 = LINE_TOP + CARD_HEIGHT + GAP;
const STATUS_TOP: i32 = AUTOSTART_TOP + CARD_HEIGHT + 12;

const ID_TRANSPARENT: usize = 101;
const ID_SLIDER: usize = 102;
const ID_LINE: usize = 103;
const ID_AUTOSTART: usize = 104;
const ID_RESTART: usize = 105;

const BM_GETCHECK: u32 = 0xF0;
const BM_SETCHECK: u32 = 0xF1;
const TBM_GETPOS: u32 = WM_USER;
const TBM_SETPOS: u32 = WM_USER + 5;
const TBM_SETRANGE: u32 = WM_USER + 6;
const TBM_SETPAGESIZE: u32 = WM_USER + 21;
const TBM_SETLINESIZE: u32 = WM_USER + 23;
const TBM_GETTHUMBRECT: u32 = WM_USER + 25;
const TBM_GETCHANNELRECT: u32 = WM_USER + 26;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mood {
    Neutral,
    Good,
    /// Something the user has to read.
    Problem,
    /// The taskbar did not cooperate. Offers to restart Explorer.
    Failed,
}

struct Fonts {
    title: Handle,
    body: Handle,
    small: Handle,
}

struct Ui {
    window: Hwnd,
    text: &'static Text,
    gdiplus: Gdiplus,
    dpi: Cell<i32>,
    theme: Cell<Theme>,
    fonts: RefCell<Fonts>,
    icon: Cell<Handle>,
    status: RefCell<(Mood, String)>,
    /// Shown instead of the regular status until the next user action.
    problem: Cell<Option<&'static str>>,
    transparent: Hwnd,
    slider: Hwnd,
    line: Hwnd,
    autostart: Hwnd,
    restart: Hwnd,
}

pub fn window() -> Option<Hwnd> {
    let window = unsafe { FindWindowExW(null_mut(), null_mut(), CLASS(), null_mut()) };
    if window.is_null() { None } else { Some(window) }
}

/// Shows the settings and returns when the window is closed. An open window is brought to the front.
pub fn run() -> i32 {
    unsafe {
        if let Some(existing) = window() {
            ShowWindow(existing, 9);
            SetForegroundWindow(existing);
            return 0;
        }
        let Some(gdiplus) = Gdiplus::load() else { return 1 };
        load_common_controls();

        let module = GetModuleHandleW(null_mut());
        let load_icon = |size| LoadImageW(module, 1 as *const u16, IMAGE_ICON, size, size, 0);
        let class = WndClassW {
            style: 0,
            proc: window_proc,
            class_extra: 0,
            window_extra: 0,
            module,
            icon: load_icon(GetSystemMetrics(SM_CXICON)),
            cursor: LoadCursorW(null_mut(), 32512 as *const u16),
            background: null_mut(),
            menu: null_mut(),
            name: CLASS(),
        };
        RegisterClassW(&class);

        const CAPTION_SYSMENU_MINIMIZE_CLIPCHILDREN: u32 = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0200_0000;
        let style = CAPTION_SYSMENU_MINIMIZE_CLIPCHILDREN;
        let work = work_area();
        // Created on the right monitor first, because only then the DPI is known.
        let window = CreateWindowExW(0, CLASS(), w!("Invisibar"), style, work.left, work.top, 100, 100, null_mut(), null_mut(), module, null_mut());
        if window.is_null() {
            return 1;
        }
        let dpi = GetDpiForWindow(window) as i32;
        let mut frame = Rect { left: 0, top: 0, right: scale(WIDTH, dpi), bottom: scale(HEIGHT, dpi) };
        AdjustWindowRectExForDpi(&mut frame, style, 0, 0, dpi as u32);
        let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
        SetWindowPos(window, null_mut(), (work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2, w, h, 0x4);

        let text = text();
        let child = |class: *const u16, title: &str, style: u32, id: usize| {
            const CHILD_VISIBLE_TABSTOP: u32 = 0x4000_0000 | 0x1000_0000 | 0x0001_0000;
            CreateWindowExW(0, class, wide(title).as_ptr(), CHILD_VISIBLE_TABSTOP | style, 0, 0, 0, 0, window, id as Handle, module, null_mut())
        };
        const BS_AUTOCHECKBOX: u32 = 0x3;
        const TBS_NOTICKS: u32 = 0x10;
        let button = w!("BUTTON");
        let ui = Box::new(Ui {
            window,
            text,
            gdiplus,
            dpi: Cell::new(dpi),
            theme: Cell::new(theme::current()),
            fonts: RefCell::new(fonts(dpi)),
            icon: Cell::new(load_icon(scale(44, dpi))),
            status: RefCell::new((Mood::Neutral, String::new())),
            problem: Cell::new(None),
            transparent: child(button, text.transparent, BS_AUTOCHECKBOX, ID_TRANSPARENT),
            // The title of the slider is not visible, but screen readers read it.
            slider: child(w!("msctls_trackbar32"), text.opacity, TBS_NOTICKS, ID_SLIDER),
            line: child(button, text.line, BS_AUTOCHECKBOX, ID_LINE),
            autostart: child(button, text.autostart, BS_AUTOCHECKBOX, ID_AUTOSTART),
            restart: child(button, text.restart_explorer, 0, ID_RESTART),
        });
        ShowWindow(ui.restart, 0);
        SendMessageW(ui.slider, TBM_SETRANGE, 0, 100 << 16);
        SendMessageW(ui.slider, TBM_SETPAGESIZE, 0, 10);
        SendMessageW(ui.slider, TBM_SETLINESIZE, 0, 5);
        ui.layout();
        ui.load_settings();
        ui.refresh_status();
        ui.style_title_bar();

        // The window keeps the pointer until the message loop ends, and the box outlives that loop.
        let ui = Box::into_raw(ui);
        SetWindowLongPtrW(window, GWLP_USERDATA, ui as isize);
        ShowWindow(window, 1);
        SetForegroundWindow(window);
        PostMessageW(window, LOAD_AUTOSTART, 0, 0);
        SetTimer(window, POLL, 250, null_mut());

        let mut message = Msg::empty();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            (*ui).jump_to_click(&message);
            if IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        drop(Box::from_raw(ui));
        0
    }
}

const GWLP_USERDATA: i32 = -21;

fn scale(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

unsafe fn load_common_controls() {
    const ICC_BAR_STANDARD: u32 = 0x4 | 0x4000;
    let module = LoadLibraryW(w!("comctl32.dll"));
    if !module.is_null() {
        let address = GetProcAddress(module, c"InitCommonControlsEx".as_ptr().cast());
        if !address.is_null() {
            transmute::<*const c_void, unsafe extern "system" fn(*const [u32; 2]) -> i32>(address)(&[8, ICC_BAR_STANDARD]);
        }
    }
}

/// The free area of the monitor with the mouse pointer.
unsafe fn work_area() -> Rect {
    let mut point = Point::default();
    GetCursorPos(&mut point);
    let mut info = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: Rect::default(), work: Rect::default(), flags: 0 };
    GetMonitorInfoW(MonitorFromPoint(point, 2), &mut info);
    info.work
}

unsafe fn fonts(dpi: i32) -> Fonts {
    const CLEARTYPE_NATURAL: u32 = 6;
    let create = |size: i32, weight: i32, face: *const u16| CreateFontW(-scale(size, dpi), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, CLEARTYPE_NATURAL, 0, face);
    Fonts {
        title: create(22, 600, w!("Segoe UI Variable Display")),
        body: create(14, 400, w!("Segoe UI Variable Text")),
        small: create(12, 400, w!("Segoe UI Variable Text")),
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.title, self.body, self.small] {
            unsafe { DeleteObject(font) };
        }
    }
}

impl Ui {
    fn px(&self, value: i32) -> i32 {
        scale(value, self.dpi.get())
    }

    unsafe fn layout(&self) {
        let place = |window, x, y, w, h| {
            SetWindowPos(window, null_mut(), self.px(x), self.px(y), self.px(w), self.px(h), 0x4 | 0x10);
        };
        place(self.transparent, MARGIN, TOP, CARD_WIDTH, CARD_HEIGHT);
        place(self.slider, MARGIN + 8, SLIDER_TOP + 46, CARD_WIDTH - 16, 30);
        place(self.line, MARGIN, LINE_TOP, CARD_WIDTH, CARD_HEIGHT);
        place(self.autostart, MARGIN, AUTOSTART_TOP, CARD_WIDTH, CARD_HEIGHT);
        place(self.restart, WIDTH - MARGIN - 140, STATUS_TOP + 2, 140, 32);
    }

    unsafe fn is_checked(&self, control: Hwnd) -> bool {
        SendMessageW(control, BM_GETCHECK, 0, 0) == 1
    }

    unsafe fn look(&self) -> Look {
        Look {
            enabled: self.is_checked(self.transparent),
            opacity: SendMessageW(self.slider, TBM_GETPOS, 0, 0).clamp(0, 100) as u8,
            hide_line: self.is_checked(self.line),
        }
    }

    unsafe fn load_settings(&self) {
        let look = settings::load();
        SendMessageW(self.transparent, BM_SETCHECK, look.enabled as usize, 0);
        SendMessageW(self.line, BM_SETCHECK, look.hide_line as usize, 0);
        SendMessageW(self.slider, TBM_SETPOS, 1, look.opacity as isize);
        self.enable_dependents(look.enabled);
    }

    unsafe fn enable_dependents(&self, enabled: bool) {
        for control in [self.slider, self.line] {
            EnableWindow(control, enabled as i32);
            InvalidateRect(control, null_mut(), 0);
        }
        InvalidateRect(self.window, null_mut(), 0);
    }

    unsafe fn save_settings(&self) {
        let look = self.look();
        settings::save(look);
        match watcher::window() {
            Some(watcher) => {
                PostMessageW(watcher, watcher::RELOAD, 0, 0);
            }
            // Switching it on should also work after the watcher was closed.
            None if look.enabled => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg("--background").spawn();
                }
            }
            None => {}
        }
        self.problem.set(None);
        SetTimer(self.window, POLL, 150, null_mut());
    }

    unsafe fn refresh_status(&self) {
        let t = self.text;
        let status = if let Some(problem) = self.problem.get() {
            (Mood::Problem, problem.into())
        } else if watcher::window().is_none() {
            (Mood::Neutral, t.not_running.into())
        } else if !self.is_checked(self.transparent) {
            (Mood::Neutral, t.off.into())
        } else {
            match inject::taskbar().and_then(state) {
                Some(Reply { phase: Phase::Failed, .. }) => (Mood::Failed, t.failed.into()),
                Some(Reply { phase: Phase::Ready, taskbars: 1, .. }) => (Mood::Good, t.active_one.into()),
                Some(Reply { phase: Phase::Ready, taskbars, .. }) if taskbars > 1 => {
                    (Mood::Good, t.active_many.replace("{}", &taskbars.to_string()))
                }
                _ => (Mood::Neutral, t.connecting.into()),
            }
        };
        if *self.status.borrow() != status {
            ShowWindow(self.restart, if status.0 == Mood::Failed { 4 } else { 0 });
            *self.status.borrow_mut() = status;
            InvalidateRect(self.window, null_mut(), 0);
        }
    }

    unsafe fn clicked(&self, id: usize) {
        match id {
            ID_TRANSPARENT => {
                self.enable_dependents(self.is_checked(self.transparent));
                self.save_settings();
            }
            ID_LINE => self.save_settings(),
            ID_AUTOSTART => {
                let wanted = self.is_checked(self.autostart);
                self.problem.set(None);
                if autostart::set(wanted).is_err() {
                    SendMessageW(self.autostart, BM_SETCHECK, !wanted as usize, 0);
                    self.problem.set(Some(self.text.autostart_failed));
                }
                self.refresh_status();
            }
            ID_RESTART => {
                EnableWindow(self.restart, 0);
                watcher::restart_explorer();
                EnableWindow(self.restart, 1);
                self.refresh_status();
            }
            _ => {}
        }
    }

    /// Windows moves a slider in steps when its track is clicked. Jump to the pointer instead.
    unsafe fn jump_to_click(&self, message: &Msg) {
        const WM_LBUTTONDOWN: u32 = 0x201;
        if message.message != WM_LBUTTONDOWN || message.window != self.slider {
            return;
        }
        let (left, right) = self.slider_range();
        let x = (message.lparam & 0xFFFF) as i16 as i32;
        let position = ((x - left) * 100 + (right - left) / 2) / (right - left).max(1);
        SendMessageW(self.slider, TBM_SETPOS, 1, position.clamp(0, 100) as isize);
        self.slider_moved();
    }

    /// Where the center of the thumb can be, in pixels.
    unsafe fn slider_range(&self) -> (i32, i32) {
        let (mut channel, mut thumb) = (Rect::default(), Rect::default());
        SendMessageW(self.slider, TBM_GETCHANNELRECT, 0, (&raw mut channel) as isize);
        SendMessageW(self.slider, TBM_GETTHUMBRECT, 0, (&raw mut thumb) as isize);
        let half = (thumb.right - thumb.left) / 2;
        (channel.left + half, channel.right - half)
    }

    unsafe fn slider_moved(&self) {
        if settings::load() != self.look() {
            self.save_settings();
            // Windows only repaints the old and new thumb positions, so ask for everything.
            InvalidateRect(self.slider, null_mut(), 0);
            InvalidateRect(self.window, null_mut(), 0);
        }
    }

    unsafe fn style_title_bar(&self) {
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_CAPTION_COLOR: u32 = 35;
        let module = LoadLibraryExW(w!("dwmapi.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return;
        }
        let address = GetProcAddress(module, c"DwmSetWindowAttribute".as_ptr().cast());
        if !address.is_null() {
            let set = transmute::<*const c_void, unsafe extern "system" fn(Hwnd, u32, *const u32, u32) -> i32>(address);
            let theme = self.theme.get();
            set(self.window, DWMWA_USE_IMMERSIVE_DARK_MODE, &(theme.dark as u32), 4);
            set(self.window, DWMWA_CAPTION_COLOR, &colorref(theme.window), 4);
        }
    }

    unsafe fn appearance_changed(&self) {
        self.theme.set(theme::current());
        self.style_title_bar();
        for window in [self.window, self.transparent, self.slider, self.line, self.autostart, self.restart] {
            InvalidateRect(window, null_mut(), 0);
        }
    }

    unsafe fn dpi_changed(&self, dpi: i32, frame: &Rect) {
        self.dpi.set(dpi);
        *self.fonts.borrow_mut() = fonts(dpi);
        let size = self.px(44);
        DestroyIcon(self.icon.replace(LoadImageW(GetModuleHandleW(null_mut()), 1 as *const u16, IMAGE_ICON, size, size, 0)));
        SetWindowPos(self.window, null_mut(), frame.left, frame.top, frame.right - frame.left, frame.bottom - frame.top, 0x4 | 0x10);
        self.layout();
        self.appearance_changed();
    }

    unsafe fn paint_window(&self, dc: Handle) {
        let theme = self.theme.get();
        let fonts = self.fonts.borrow();
        let c = Canvas::new(&self.gdiplus, dc, self.window, theme.window);
        let area = |x, y, w, h| Rect { left: self.px(x), top: self.px(y), right: self.px(x + w), bottom: self.px(y + h) };

        DrawIconEx(c.dc, self.px(MARGIN), self.px(22), self.icon.get(), self.px(44), self.px(44), 0, null_mut(), 3);
        c.text("Invisibar", fonts.title, theme.text, area(MARGIN + 58, 18, 240, 30), LEFT);
        c.text(self.text.tagline, fonts.small, theme.muted, area(MARGIN + 58, 48, 260, 18), LEFT);
        c.text(concat!("v", env!("CARGO_PKG_VERSION")), fonts.small, theme.muted, area(WIDTH - MARGIN - 60, 26, 60, 18), 0x2);

        let on = self.is_checked(self.transparent);
        let card = if on { theme } else { theme.faded() };
        c.bordered(self.px(MARGIN), self.px(SLIDER_TOP), self.px(CARD_WIDTH), self.px(SLIDER_CARD_HEIGHT), self.px(7), self.px(1), theme.border, theme.card);
        c.text(self.text.opacity, fonts.body, card.text, area(MARGIN + 16, SLIDER_TOP + 14, 240, 22), LEFT);
        let value = SendMessageW(self.slider, TBM_GETPOS, 0, 0);
        let value = if value == 0 { self.text.clear.to_string() } else { format!("{value} %") };
        c.text(&value, fonts.body, card.muted, area(WIDTH - MARGIN - 96, SLIDER_TOP + 14, 80, 22), 0x2);

        self.paint_status(&c, &fonts, theme);
    }

    unsafe fn paint_status(&self, c: &Canvas, fonts: &Fonts, theme: Theme) {
        let status = self.status.borrow();
        let (mood, text) = (status.0, &status.1);
        let dot: Color = match mood {
            Mood::Neutral => theme.outline,
            Mood::Good => 0x30A46C,
            Mood::Problem | Mood::Failed => 0xE5484D,
        };
        c.circle(self.px(MARGIN + 8) as f32, self.px(STATUS_TOP + 18) as f32, self.px(4) as f32, dot);

        let mut rect = Rect { left: self.px(MARGIN + 22), top: self.px(STATUS_TOP), right: self.px(WIDTH - MARGIN), bottom: self.px(STATUS_TOP + 36) };
        if mood == Mood::Failed {
            // Two lines next to the button.
            const WORDBREAK_NOPREFIX: u32 = 0x10 | 0x800;
            rect.right = self.px(WIDTH - MARGIN - 152);
            let previous = SelectObject(c.dc, fonts.small);
            SetTextColor(c.dc, colorref(theme.text));
            DrawTextW(c.dc, wide(text).as_ptr(), -1, &mut rect, WORDBREAK_NOPREFIX);
            SelectObject(c.dc, previous);
        } else {
            c.text(text, fonts.small, theme.muted, rect, LEFT);
        }
    }

    unsafe fn paint_toggle(&self, control: Hwnd, dc: Handle, state: u32, title: &str, hint: &str) {
        let base = self.theme.get();
        let theme = if state & DISABLED != 0 { base.faded() } else { base };
        let fonts = self.fonts.borrow();
        let c = Canvas::new(&self.gdiplus, dc, control, base.window);
        let fill = if state & HOT != 0 && state & DISABLED == 0 { theme.hover } else { theme.card };
        self.paint_focus(&c, state, base, fill);

        let left = self.px(16);
        let right = c.width - self.px(76);
        let middle = c.height / 2;
        c.text(title, fonts.body, theme.text, Rect { left, top: middle - self.px(20), right, bottom: middle + self.px(1) }, LEFT);
        c.text(hint, fonts.small, theme.muted, Rect { left, top: middle + self.px(1), right, bottom: middle + self.px(19) }, LEFT);

        let (w, h) = (self.px(40), self.px(20));
        let (x, y) = (c.width - self.px(16) - w, middle - h / 2);
        let radius = self.px(if state & HOT != 0 { 14 } else { 12 }) as f32 / 2.0;
        let center = y as f32 + h as f32 / 2.0;
        if self.is_checked(control) {
            c.round(x, y, w, h, h / 2, theme.accent);
            c.circle((x + w - h / 2) as f32, center, radius, theme.on_accent);
        } else {
            c.bordered(x, y, w, h, h / 2, self.px(1), theme.outline, fill);
            c.circle((x + h / 2) as f32, center, radius, theme.outline);
        }
    }

    /// The card itself, with a ring around it when it was reached by keyboard.
    unsafe fn paint_focus(&self, c: &Canvas, state: u32, theme: Theme, fill: Color) {
        if state & FOCUS != 0 && state & SHOW_FOCUS != 0 {
            c.bordered(0, 0, c.width, c.height, self.px(7), self.px(2), theme.text, fill);
        } else {
            c.bordered(0, 0, c.width, c.height, self.px(7), self.px(1), theme.border, fill);
        }
    }

    unsafe fn paint_button(&self, control: Hwnd, dc: Handle, state: u32, title: &str) {
        let theme = self.theme.get();
        let c = Canvas::new(&self.gdiplus, dc, control, theme.window);
        let fill = if state & HOT != 0 { theme.hover } else { theme.card };
        self.paint_focus(&c, state, theme, fill);
        c.text(title, self.fonts.borrow().small, theme.text, Rect { left: 0, top: 0, right: c.width, bottom: c.height }, CENTER);
    }

    unsafe fn paint_slider(&self, dc: Handle, focused: bool) {
        let base = self.theme.get();
        let theme = if IsWindowEnabled(self.slider) == 0 { base.faded() } else { base };
        let c = Canvas::new(&self.gdiplus, dc, self.slider, base.card);
        let (left, right) = self.slider_range();
        // The painted thumb is larger than the native one and must not be cut off at the ends.
        let edge = self.px(10) + 1;
        let (left, right) = (left.max(edge), right.min(c.width - edge));
        let position = SendMessageW(self.slider, TBM_GETPOS, 0, 0) as i32;
        let x = left + (right - left) * position / 100;
        let (middle, thickness) = (c.height / 2, self.px(4));
        c.round(left, middle - thickness / 2, right - left, thickness, thickness / 2, mix(theme.outline, base.card, 25));
        if x > left {
            c.round(left, middle - thickness / 2, x - left, thickness, thickness / 2, theme.accent);
        }
        let ring = if focused { base.text } else { mix(base.card, base.text, 25) };
        c.circle(x as f32, middle as f32, self.px(20) as f32 / 2.0, ring);
        c.circle(x as f32, middle as f32, self.px(18) as f32 / 2.0, mix(base.card, 0xFFFFFF, 12));
        c.circle(x as f32, middle as f32, self.px(10) as f32 / 2.0, theme.accent);
    }

    /// Paints a control. Returns false if it is not one of ours.
    unsafe fn custom_draw(&self, draw: &NmCustomDraw) -> bool {
        let t = self.text;
        match draw.header.id {
            ID_TRANSPARENT => self.paint_toggle(self.transparent, draw.dc, draw.state, t.transparent, t.transparent_hint),
            ID_LINE => self.paint_toggle(self.line, draw.dc, draw.state, t.line, t.line_hint),
            ID_AUTOSTART => self.paint_toggle(self.autostart, draw.dc, draw.state, t.autostart, t.autostart_hint),
            ID_RESTART => self.paint_button(self.restart, draw.dc, draw.state, t.restart_explorer),
            ID_SLIDER => self.paint_slider(draw.dc, draw.state & FOCUS != 0),
            _ => return false,
        }
        true
    }
}

// Item states of NM_CUSTOMDRAW
const DISABLED: u32 = 0x4;
const FOCUS: u32 = 0x10;
const HOT: u32 = 0x40;
const SHOW_FOCUS: u32 = 0x200;

unsafe extern "system" fn window_proc(window: Hwnd, message: u32, w: usize, l: isize) -> isize {
    const WM_ERASEBKGND: u32 = 0x14;
    const WM_SETTINGCHANGE: u32 = 0x1A;
    const WM_NOTIFY: u32 = 0x4E;
    const WM_COMMAND: u32 = 0x111;
    const WM_HSCROLL: u32 = 0x114;
    const WM_CTLCOLORSTATIC: u32 = 0x138;
    const WM_DPICHANGED: u32 = 0x2E0;
    const NM_CUSTOMDRAW: i32 = -12;
    const CDRF_SKIPDEFAULT: isize = 4;
    const IDCANCEL: usize = 2;

    let ui = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Ui;
    if message == WM_DESTROY {
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        PostQuitMessage(0);
        return 0;
    }
    let Some(ui) = ui.as_ref() else {
        return DefWindowProcW(window, message, w, l);
    };
    match message {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut paint = std::mem::zeroed();
            let dc = BeginPaint(window, &mut paint);
            ui.paint_window(dc);
            EndPaint(window, &paint);
        }
        WM_NOTIFY if (*(l as *const NmHdr)).code == NM_CUSTOMDRAW => {
            if ui.custom_draw(&*(l as *const NmCustomDraw)) {
                return CDRF_SKIPDEFAULT;
            }
        }
        // Escape closes the window.
        WM_COMMAND if w & 0xFFFF == IDCANCEL => {
            DestroyWindow(window);
        }
        WM_COMMAND if w >> 16 == 0 => ui.clicked(w & 0xFFFF),
        WM_HSCROLL => ui.slider_moved(),
        // The background Windows erases the slider with, which would otherwise flash.
        WM_CTLCOLORSTATIC => {
            const DC_BRUSH: i32 = 18;
            SetDCBrushColor(w as Handle, colorref(ui.theme.get().card));
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_TIMER => {
            SetTimer(window, POLL, 1000, null_mut());
            ui.refresh_status();
        }
        LOAD_AUTOSTART => {
            SendMessageW(ui.autostart, BM_SETCHECK, autostart::is_on() as usize, 0);
        }
        watcher::RELOAD => {
            ui.load_settings();
            ui.refresh_status();
        }
        WM_SETTINGCHANGE => ui.appearance_changed(),
        WM_DPICHANGED => ui.dpi_changed((w & 0xFFFF) as i32, &*(l as *const Rect)),
        _ => return DefWindowProcW(window, message, w, l),
    }
    0
}

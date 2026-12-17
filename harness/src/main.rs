//! A stand-in for the taskbar: a window with XAML islands named like the ones in Explorer.
//! Answers `Invisibar.Test`: wParam 0 to 4 returns an opacity in percent plus 1000, 10 adds a second
//! taskbar, 11 removes it.
use shared::{win::*, winrt::*, *};
use std::{cell::RefCell, ffi::c_void, mem::transmute, ptr::null_mut};

const IID_XAML_READER: Guid = Guid(0x9891C6BD, 0x534F, 0x4955, [0xB8, 0x5A, 0x8A, 0x8D, 0xC0, 0xDC, 0xA6, 0x02]);
const IID_MANAGER: Guid = Guid(0x28258A12, 0x7D82, 0x505B, [0xB2, 0x10, 0x71, 0x2B, 0x04, 0xA5, 0x88, 0x82]);
const IID_ISLAND_FACTORY: Guid = Guid(0x5CD61DC0, 0x2561, 0x56E1, [0x8E, 0x75, 0x6E, 0x44, 0x17, 0x38, 0x05, 0xE3]);
const IID_ISLAND_NATIVE: Guid = Guid(0x3CBCF1BF, 0x2F76, 0x4E9C, [0x96, 0xAB, 0xE8, 0x4B, 0x37, 0x97, 0x25, 0x54]);

const NS: &str = r#"xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml""#;
const TASKBAR: &str = r#"<Grid NS><Grid x:Name="TaskbarFrame"><Grid><Grid x:Name="BackgroundControl"><Grid>
  <Rectangle x:Name="BackgroundFill" Fill="Red"/>
  <Rectangle x:Name="BackgroundStroke" Fill="Blue" Height="1" Opacity="0.5"/>
</Grid></Grid></Grid></Grid></Grid>"#;
const UNRELATED: &str = r#"<Grid NS><Rectangle x:Name="BackgroundFill" Fill="Red"/></Grid>"#;
const FLYOUT: &str = r#"<Grid NS><Grid x:Name="TaskbarFrame"><Grid x:Name="HoverFlyoutBackgroundControl">
  <Rectangle x:Name="BackgroundFill" Fill="Red"/></Grid></Grid></Grid>"#;

thread_local! {
    static ELEMENTS: RefCell<Vec<Com>> = const { RefCell::new(Vec::new()) };
    static LAST_ISLAND: RefCell<Option<Com>> = const { RefCell::new(None) };
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Creates an island and remembers the named elements.
unsafe fn island(c: &Combase, window: Hwnd, y: i32, xaml: &str, names: &[&str]) -> Option<()> {
    let factory = c.factory(&utf16("Windows.UI.Xaml.Hosting.DesktopWindowXamlSource"), &IID_ISLAND_FACTORY)?;
    let create: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void, *mut *mut c_void) -> Hresult = transmute(factory.method(6));
    let (mut inner, mut source) = (null_mut(), null_mut());
    if create(factory.as_ptr(), null_mut(), &mut inner, &mut source) < 0 {
        return None;
    }
    let source = Com::from_raw(source)?;
    let native = source.query(&IID_ISLAND_NATIVE)?;
    let attach: unsafe extern "system" fn(*mut c_void, Hwnd) -> Hresult = transmute(native.method(3));
    if attach(native.as_ptr(), window) < 0 {
        return None;
    }
    let mut child = null_mut();
    let child_window: unsafe extern "system" fn(*mut c_void, *mut Hwnd) -> Hresult = transmute(native.method(4));
    child_window(native.as_ptr(), &mut child);

    let reader = c.factory(&utf16("Windows.UI.Xaml.Markup.XamlReader"), &IID_XAML_READER)?;
    let load: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> Hresult = transmute(reader.method(6));
    let mut tree = null_mut();
    if c.with_string(&utf16(&xaml.replacen("NS", NS, 1)), |text| load(reader.as_ptr(), text, &mut tree))? < 0 {
        return None;
    }
    let tree = Com::from_raw(tree)?;
    let root = tree.query(&IID_UI_ELEMENT)?;
    let set_content: unsafe extern "system" fn(*mut c_void, *mut c_void) -> Hresult = transmute(source.method(7));
    if set_content(source.as_ptr(), root.as_ptr()) < 0 {
        return None;
    }
    SetWindowPos(child, null_mut(), 0, y, 400, 40, 0x40);

    let frame = tree.query(&IID_FRAMEWORK_ELEMENT)?;
    let find: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> Hresult = transmute(frame.method(51));
    for name in names {
        let mut element = null_mut();
        c.with_string(&utf16(name), |text| find(frame.as_ptr(), text, &mut element))?;
        let element = Com::from_raw(element)?.query(&IID_UI_ELEMENT)?;
        ELEMENTS.with_borrow_mut(|e| e.push(element));
    }
    if let Some(previous) = LAST_ISLAND.replace(Some(source)) {
        std::mem::forget(previous);
    }
    Some(())
}

unsafe extern "system" fn window_proc(window: Hwnd, message: u32, w: usize, l: isize) -> isize {
    if message == RegisterWindowMessageW(w!("Invisibar.Test")) {
        if w == 10 {
            return Combase::load().and_then(|c| island(&c, window, 160, TASKBAR, &["BackgroundFill"])).is_some() as isize;
        }
        if w == 11 {
            ELEMENTS.with_borrow_mut(|e| e.pop());
            let Some(island) = LAST_ISLAND.take() else { return 0 };
            let set_content: unsafe extern "system" fn(*mut c_void, *mut c_void) -> Hresult = transmute(island.method(7));
            return (set_content(island.as_ptr(), null_mut()) >= 0) as isize;
        }
        let element = ELEMENTS.with_borrow(|e| e.get(w).cloned());
        return element.and_then(|e| opacity(&e)).map_or(-1, |o| (o * 100.0).round() as isize + 1000);
    }
    if message == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(window, message, w, l)
}

fn main() {
    unsafe {
        CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
        let c = Combase::load().expect("combase");
        let manager = c.factory(&utf16("Windows.UI.Xaml.Hosting.WindowsXamlManager"), &IID_MANAGER).expect("WindowsXamlManager");
        let initialize: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult = transmute(manager.method(6));
        let mut xaml = null_mut();
        let hr = initialize(manager.as_ptr(), &mut xaml);
        assert!(hr >= 0, "InitializeForCurrentThread 0x{hr:08X}");

        let class = WndClassW {
            style: 0, proc: window_proc, class_extra: 0, window_extra: 0, module: GetModuleHandleW(null_mut()),
            icon: null_mut(), cursor: null_mut(), background: null_mut(), menu: null_mut(), name: w!("Invisibar.FakeTaskbar"),
        };
        RegisterClassW(&class);
        // Far off screen, so the test does not get in the way.
        let window = CreateWindowExW(WS_EX_TOOLWINDOW, class.name, class.name, WS_POPUP, -20000, -20000, 400, 240, null_mut(), null_mut(), class.module, null_mut());
        island(&c, window, 0, TASKBAR, &["BackgroundFill", "BackgroundStroke"]).expect("taskbar");
        island(&c, window, 60, UNRELATED, &["BackgroundFill"]).expect("unrelated");
        island(&c, window, 110, FLYOUT, &["BackgroundFill"]).expect("flyout");
        ShowWindow(window, 4);
        println!("{}", window as usize);

        let mut message = Msg::empty();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

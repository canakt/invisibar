//! Flicker-free drawing: smooth shapes through GDI+ and crisp text through GDI.
use crate::{sys::*, wide};
use shared::{w, win::*};
use std::{ffi::c_void, mem::transmute, ptr::null_mut};

/// 0x00RRGGBB
pub type Color = u32;

pub const fn colorref(c: Color) -> u32 {
    (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
}

/// Mixes two colors. `share` is the part of `b` in percent.
pub fn mix(a: Color, b: Color, share: u32) -> Color {
    let channel = |shift: u32| ((a >> shift & 0xFF) * (100 - share) + (b >> shift & 0xFF) * share) / 100;
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

#[repr(C)]
struct StartupInput {
    version: u32,
    callback: *const c_void,
    suppress_thread: i32,
    suppress_codecs: i32,
}

macro_rules! gdiplus {
    ($($name:ident: fn($($arg:ty),*);)*) => {
        #[allow(non_snake_case)]
        pub struct Gdiplus { $($name: unsafe extern "system" fn($($arg),*) -> i32,)* }
        impl Gdiplus {
            /// Loaded by hand, so that the watcher never pulls in GDI+.
            pub fn load() -> Option<Self> {
                unsafe {
                    let module = LoadLibraryExW(w!("gdiplus.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                    if module.is_null() { return None; }
                    $(let $name = GetProcAddress(module, concat!(stringify!($name), "\0").as_ptr());
                      if $name.is_null() { return None; })*
                    let this = Self { $($name: transmute::<*const c_void, unsafe extern "system" fn($($arg),*) -> i32>($name),)* };
                    let input = StartupInput { version: 1, callback: null_mut(), suppress_thread: 0, suppress_codecs: 1 };
                    let mut token = 0usize;
                    if (this.GdiplusStartup)(&mut token, (&raw const input).cast(), null_mut()) != 0 { return None; }
                    Some(this)
                }
            }
        }
    };
}

#[allow(non_snake_case)]
mod api {
    use super::*;
    gdiplus! {
        GdiplusStartup: fn(*mut usize, *const c_void, *mut c_void);
        GdipCreateFromHDC: fn(Handle, *mut Handle);
        GdipDeleteGraphics: fn(Handle);
        GdipSetSmoothingMode: fn(Handle, i32);
        GdipSetPixelOffsetMode: fn(Handle, i32);
        GdipCreateSolidFill: fn(u32, *mut Handle);
        GdipDeleteBrush: fn(Handle);
        GdipCreatePath: fn(i32, *mut Handle);
        GdipAddPathArc: fn(Handle, f32, f32, f32, f32, f32, f32);
        GdipClosePathFigure: fn(Handle);
        GdipFillPath: fn(Handle, Handle, Handle);
        GdipDeletePath: fn(Handle);
    }

    impl Gdiplus {
        /// Fills a rounded rectangle. With a radius of half the height it becomes a pill or a circle.
        pub unsafe fn fill_round(&self, dc: Handle, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
            let (mut graphics, mut brush, mut path) = (null_mut(), null_mut(), null_mut());
            (self.GdipCreateFromHDC)(dc, &mut graphics);
            (self.GdipSetSmoothingMode)(graphics, 4);
            (self.GdipSetPixelOffsetMode)(graphics, 4);
            (self.GdipCreateSolidFill)(0xFF00_0000 | color, &mut brush);
            (self.GdipCreatePath)(0, &mut path);
            let d = (2.0 * radius).min(w).min(h);
            for (ax, ay, angle) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
                (self.GdipAddPathArc)(path, ax, ay, d, d, angle, 90.0);
            }
            (self.GdipClosePathFigure)(path);
            (self.GdipFillPath)(graphics, brush, path);
            (self.GdipDeletePath)(path);
            (self.GdipDeleteBrush)(brush);
            (self.GdipDeleteGraphics)(graphics);
        }
    }
}
pub use api::Gdiplus;

/// An off-screen bitmap that is copied to the target in one go when dropped.
pub struct Canvas<'a> {
    gdiplus: &'a Gdiplus,
    target: Handle,
    pub dc: Handle,
    bitmap: Handle,
    previous: Handle,
    pub width: i32,
    pub height: i32,
}

pub const LEFT: u32 = 0x0;
pub const CENTER: u32 = 0x1;

impl<'a> Canvas<'a> {
    pub unsafe fn new(gdiplus: &'a Gdiplus, target: Handle, window: Hwnd, background: Color) -> Self {
        let mut rect = Rect::default();
        GetClientRect(window, &mut rect);
        let dc = CreateCompatibleDC(target);
        let bitmap = CreateCompatibleBitmap(target, rect.right.max(1), rect.bottom.max(1));
        let previous = SelectObject(dc, bitmap);
        let brush = CreateSolidBrush(colorref(background));
        FillRect(dc, &rect, brush);
        DeleteObject(brush);
        SetBkMode(dc, 1);
        Self { gdiplus, target, dc, bitmap, previous, width: rect.right, height: rect.bottom }
    }

    pub fn round(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, color: Color) {
        unsafe { self.gdiplus.fill_round(self.dc, x as f32, y as f32, w as f32, h as f32, radius as f32, color) };
    }

    pub fn circle(&self, center_x: f32, center_y: f32, radius: f32, color: Color) {
        unsafe { self.gdiplus.fill_round(self.dc, center_x - radius, center_y - radius, 2.0 * radius, 2.0 * radius, radius, color) };
    }

    /// A filled shape with a border of `thickness`.
    #[allow(clippy::too_many_arguments)]
    pub fn bordered(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, thickness: i32, border: Color, fill: Color) {
        self.round(x, y, w, h, radius, border);
        self.round(x + thickness, y + thickness, w - 2 * thickness, h - 2 * thickness, (radius - thickness).max(0), fill);
    }

    /// One line of text, vertically centered in the rectangle.
    pub fn text(&self, text: &str, font: Handle, color: Color, mut rect: Rect, alignment: u32) {
        const VCENTER_SINGLELINE_NOPREFIX_ELLIPSIS: u32 = 0x4 | 0x20 | 0x800 | 0x8000;
        let text = wide(text);
        unsafe {
            let previous = SelectObject(self.dc, font);
            SetTextColor(self.dc, colorref(color));
            DrawTextW(self.dc, text.as_ptr(), -1, &mut rect, VCENTER_SINGLELINE_NOPREFIX_ELLIPSIS | alignment);
            SelectObject(self.dc, previous);
        }
    }
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        const SRCCOPY: u32 = 0x00CC_0020;
        unsafe {
            BitBlt(self.target, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY);
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(colorref(0x112233), 0x332211);
        assert_eq!(mix(0x000000, 0xFFFFFF, 0), 0x000000);
        assert_eq!(mix(0x000000, 0xFFFFFF, 100), 0xFFFFFF);
        assert_eq!(mix(0x204060, 0x406080, 50), 0x305070);
    }
}

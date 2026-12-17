//! Colors that follow Windows: light, dark and high contrast.
use super::paint::{mix, Color};
use crate::{settings::read_dword, sys::*};
use shared::w;
use std::{mem::size_of, ptr::null_mut};

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub window: Color,
    pub card: Color,
    pub hover: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub outline: Color,
}

pub fn current() -> Theme {
    if let Some(theme) = high_contrast() {
        return theme;
    }
    let light = read_dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme")) != Some(0);
    if light {
        Theme {
            dark: false, window: 0xF3F3F3, card: 0xFDFDFD, hover: 0xF7F7F7, border: 0xE3E3E3, text: 0x1A1A1A, muted: 0x5F5F5F,
            accent: 0x4B5BD7, on_accent: 0xFFFFFF, outline: 0x868686,
        }
    } else {
        Theme {
            dark: true, window: 0x202020, card: 0x2B2B2B, hover: 0x323232, border: 0x1D1D1D, text: 0xFFFFFF, muted: 0xC0C0C0,
            accent: 0x8CA2FF, on_accent: 0x000000, outline: 0x9E9E9E,
        }
    }
}

fn high_contrast() -> Option<Theme> {
    const SPI_GETHIGHCONTRAST: u32 = 0x42;
    let mut info = HighContrastW { size: size_of::<HighContrastW>() as u32, flags: 0, scheme: null_mut() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.size, (&raw mut info).cast(), 0) };
    if info.flags & 1 == 0 {
        return None;
    }
    let system = |index| {
        let c = unsafe { GetSysColor(index) };
        (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
    };
    let (window, text, highlight, on_highlight) = (system(5), system(8), system(13), system(14));
    let brightness = (window >> 16 & 0xFF) + (window >> 8 & 0xFF) + (window & 0xFF);
    Some(Theme {
        dark: brightness < 384, window, card: window, hover: window, border: text, text, muted: text,
        accent: highlight, on_accent: on_highlight, outline: text,
    })
}

impl Theme {
    /// The same theme with everything on the cards faded, for disabled controls.
    pub fn faded(self) -> Self {
        let fade = |c| mix(c, self.card, 55);
        Self { text: fade(self.text), muted: fade(self.muted), accent: fade(self.accent), outline: fade(self.outline), ..self }
    }
}

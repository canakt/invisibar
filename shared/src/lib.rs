//! Win32 declarations and the message protocol between the app and the DLL inside Explorer.
#![allow(non_snake_case, clippy::missing_safety_doc)]

pub mod win;
pub mod winrt;

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use win::*;

/// Converts an ASCII literal to null-terminated UTF-16 at compile time.
pub const fn ascii_to_utf16<const N: usize>(text: &str) -> [u16; N] {
    let bytes = text.as_bytes();
    let mut out = [0u16; N];
    let mut i = 0;
    while i < bytes.len() {
        assert!(bytes[i] < 128, "ASCII only");
        out[i] = bytes[i] as u16;
        i += 1;
    }
    out
}

/// Pointer to a static, null-terminated UTF-16 string.
#[macro_export]
macro_rules! w {
    ($text:expr) => {{
        const LEN: usize = $text.len() + 1;
        static TEXT: [u16; LEN] = $crate::ascii_to_utf16::<LEN>($text);
        TEXT.as_ptr()
    }};
}

// Commands in wParam of the control message. START and APPLY carry a packed `Look` in lParam.
pub const START: usize = 0;
pub const APPLY: usize = 1;
pub const STATE: usize = 2;
pub const ERROR: usize = 3;
pub const SINCE: usize = 4;

/// How the taskbar background should look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub enabled: bool,
    /// Remaining strength of the background in percent. 0 is fully clear.
    pub opacity: u8,
    pub hide_line: bool,
}

impl Look {
    pub const fn pack(self) -> isize {
        self.enabled as isize | (self.hide_line as isize) << 1 | (self.opacity as isize) << 8
    }

    pub const fn unpack(value: isize) -> Self {
        let opacity = (value >> 8) as u8;
        Self { enabled: value & 1 != 0, hide_line: value & 2 != 0, opacity: if opacity > 100 { 100 } else { opacity } }
    }

    /// Target opacity of the background, given the one Windows uses.
    pub fn fill(self, original: f64) -> f64 {
        if self.enabled { original * self.opacity as f64 / 100.0 } else { original }
    }

    /// Target opacity of the thin line above the taskbar.
    pub fn line(self, original: f64) -> f64 {
        if self.enabled && self.hide_line { 0.0 } else { original }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle = 0,
    Connecting = 1,
    Ready = 2,
    Failed = 3,
}

impl Phase {
    pub const fn from(value: u8) -> Self {
        match value {
            0 => Phase::Idle,
            1 => Phase::Connecting,
            2 => Phase::Ready,
            _ => Phase::Failed,
        }
    }
}

const MAGIC: u64 = 0x4956_4252; // "IVBR"

/// The DLL's answer to START, APPLY and STATE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reply {
    pub phase: Phase,
    pub taskbars: u16,
    pub enabled: bool,
}

impl Reply {
    pub const fn pack(self) -> usize {
        ((MAGIC << 32) | ((self.enabled as u64) << 24) | ((self.taskbars as u64) << 8) | self.phase as u64) as usize
    }

    /// `None` if the answer did not come from our DLL.
    pub const fn unpack(value: usize) -> Option<Self> {
        let value = value as u64;
        if value >> 32 != MAGIC {
            return None;
        }
        Some(Self { phase: Phase::from(value as u8), taskbars: (value >> 8) as u16, enabled: (value >> 24) & 1 == 1 })
    }
}

/// The trailing number is the protocol version. Raise it when `Look` or `Reply` change their layout.
pub fn control_message() -> u32 {
    static ID: AtomicU32 = AtomicU32::new(0);
    let mut id = ID.load(Relaxed);
    if id == 0 {
        id = unsafe { RegisterWindowMessageW(w!("Invisibar.Control.1")) };
        ID.store(id, Relaxed);
    }
    id
}

/// Sends a command and waits at most `timeout_ms` for the raw answer.
pub fn ask(window: Hwnd, command: usize, argument: isize, timeout_ms: u32) -> Option<usize> {
    let mut answer = 0usize;
    let ok = unsafe { SendMessageTimeoutW(window, control_message(), command, argument, SMTO_NORMAL, timeout_ms, &mut answer) };
    if ok != 0 { Some(answer) } else { None }
}

/// Applies a look. `None` if our DLL is not in that window's process.
pub fn apply(window: Hwnd, look: Look) -> Option<Reply> {
    Reply::unpack(ask(window, APPLY, look.pack(), 5000)?)
}

pub fn state(window: Hwnd) -> Option<Reply> {
    Reply::unpack(ask(window, STATE, 0, 5000)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_survives_packing() {
        for reply in [
            Reply { phase: Phase::Ready, taskbars: 2, enabled: true },
            Reply { phase: Phase::Failed, taskbars: 0, enabled: false },
            Reply { phase: Phase::Connecting, taskbars: u16::MAX, enabled: true },
        ] {
            assert_eq!(Reply::unpack(reply.pack()), Some(reply));
            assert!(reply.pack() as isize > 0);
        }
    }

    #[test]
    fn foreign_answers_are_rejected() {
        for value in [0, 1, usize::MAX] {
            assert_eq!(Reply::unpack(value), None);
        }
    }

    #[test]
    fn look_survives_packing_and_clamps() {
        for look in [
            Look { enabled: true, opacity: 0, hide_line: true },
            Look { enabled: false, opacity: 100, hide_line: false },
            Look { enabled: true, opacity: 37, hide_line: false },
        ] {
            assert_eq!(Look::unpack(look.pack()), look);
        }
        assert_eq!(Look::unpack(255 << 8).opacity, 100);
    }

    #[test]
    fn look_scales_the_original_opacity() {
        let look = Look { enabled: true, opacity: 50, hide_line: true };
        assert_eq!((look.fill(1.0), look.line(0.5)), (0.5, 0.0));
        assert_eq!(Look { hide_line: false, ..look }.line(0.5), 0.5);
        let off = Look { enabled: false, ..look };
        assert_eq!((off.fill(0.8), off.line(0.5)), (0.8, 0.5));
    }

    #[test]
    fn utf16_is_null_terminated() {
        assert_eq!(ascii_to_utf16::<4>("abc"), [97, 98, 99, 0]);
    }
}

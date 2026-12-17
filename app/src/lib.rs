//! Everything the executable does, kept out of `main.rs` so that the tests can use it.
#![allow(clippy::missing_safety_doc)]

pub mod autostart;
pub mod cli;
pub mod guard;
pub mod inject;
pub mod settings;
pub mod sys;
pub mod text;
pub mod ui;
pub mod watcher;

/// Null-terminated UTF-16.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

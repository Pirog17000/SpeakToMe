// Copyright (c) Michael Susha aka Pirog, 2026
//! macOS 13+.
mod audio;
mod hotkey;
mod input;
mod overlay;
mod sys;
mod tray;

pub use audio::Mic;
pub use input::{clicked, copy, focus, type_text};
pub use overlay::{Overlay, Text};
pub use sys::preview_pause;
pub use tray::{Handle, run};

use objc2::rc::autoreleasepool;
use objc2_foundation::NSLocale;
use std::path::PathBuf;

/// Для потока, который открывает микрофон.
pub fn init_thread() {}

/// Первый язык системы не русский.
pub fn system_english() -> bool {
    autoreleasepool(|_| !NSLocale::preferredLanguages().firstObject().is_some_and(|l| l.to_string().starts_with("ru")))
}

/// Внутри .app писать нельзя: сломается подпись.
pub fn settings_file() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/SpeakToMe.lang")
}

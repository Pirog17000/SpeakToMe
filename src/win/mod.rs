// Copyright (c) Michael Susha aka Pirog, 2026
//! Windows.
mod audio;
mod hotkey;
mod input;
mod overlay;
mod tray;

pub use audio::Mic;
pub use input::{clicked, copy, focus, type_text};
pub use overlay::{Overlay, Text};
pub use tray::Handle;

use std::path::PathBuf;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// Для потока, который открывает микрофон.
pub fn init_thread() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// Windows показывает интерфейс не на русском.
pub fn system_english() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3FF != 0x19 }
}

pub fn settings_file() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_extension("lang")
}

pub fn run() {
    if let Err(e) = tray::run() {
        tray::fatal(&e.message());
    }
}

/// Пауза между кадрами для examples/overlay.
pub fn preview_pause() {
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    std::thread::sleep(std::time::Duration::from_millis(15));
}

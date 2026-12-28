// Copyright (c) Michael Susha aka Pirog, 2026
//! Нажатия клавиш, фокус и буфер обмена.
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo};
use windows::core::w;

/// Метка наших нажатий: по ней хук отличает их от нажатий пользователя.
pub const TAG: usize = 0x5350_4B4D;

fn input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: TAG } } }
}

pub fn key(vk: VIRTUAL_KEY, down: bool) -> INPUT {
    let ext = if vk == VK_RCONTROL { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    input(vk, 0, if down { ext } else { ext | KEYEVENTF_KEYUP })
}

pub fn send(keys: &[INPUT]) {
    if !keys.is_empty() {
        unsafe { SendInput(keys, size_of::<INPUT>() as i32) };
    }
}

/// Поле, куда сейчас идёт ввод.
pub fn focus() -> isize {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let hwnd = if GetGUIThreadInfo(0, &mut g).is_ok() && !g.hwndFocus.is_invalid() { g.hwndFocus } else { GetForegroundWindow() };
        hwnd.0 as isize
    }
}

/// Нажималась ли мышь с прошлого вызова.
pub fn clicked() -> bool {
    // без короткого замыкания: вызов сбрасывает признак «нажималась с прошлого опроса»
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) | GetAsyncKeyState(VK_RBUTTON.0 as i32)) != 0 }
}

/// Стирает `erase` символов и печатает `add`.
pub fn type_text(erase: usize, add: &str) {
    let mut keys = Vec::with_capacity(2 * (erase + add.len()));
    for _ in 0..erase {
        keys.extend([key(VK_BACK, true), key(VK_BACK, false)]);
    }
    for u in add.encode_utf16() {
        keys.extend([input(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE), input(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
    }
    send(&keys);
}

/// Кладёт текст в буфер обмена. Черновики (`last == false`) не попадают в историю Win+V и в облако.
pub fn copy(owner: HWND, text: &str, last: bool) -> bool {
    unsafe {
        // буфер может на миг держать другая программа
        if !(0..10).any(|_| OpenClipboard(Some(owner)).is_ok() || { std::thread::sleep(Duration::from_millis(5)); false }) {
            return false;
        }
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let ok = EmptyClipboard().is_ok() && put(13, &units); // CF_UNICODETEXT
        if ok && !last {
            for name in [w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard"), w!("ExcludeClipboardContentFromMonitorProcessing")] {
                put(RegisterClipboardFormatW(name), &[0u16, 0]);
            }
        }
        let _ = CloseClipboard();
        ok
    }
}

unsafe fn put(format: u32, data: &[u16]) -> bool {
    unsafe {
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, size_of_val(data)) else { return false };
        std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(mem) as *mut u16, data.len());
        let _ = GlobalUnlock(mem);
        let ok = SetClipboardData(format, Some(HANDLE(mem.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(mem));
        }
        ok
    }
}

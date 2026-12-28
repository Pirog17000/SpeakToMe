// Copyright (c) Michael Susha aka Pirog, 2026
//! Нажатия клавиш, фокус и буфер обмена.
use super::sys::*;
use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSString, ns_string};
use std::ptr::null_mut;

/// Метка наших нажатий: по ней перехват отличает их от нажатий пользователя.
pub const TAG: i64 = 0x5350_4B4D;
pub const USER_DATA: u32 = 42; // kCGEventSourceUserData

const BACKSPACE: u16 = 51;
/// Больше символов в одно событие macOS не берёт.
const PER_EVENT: usize = 20;

/// Нажатие с отпусканием. Модификаторы у события свои, зажатая пользователем клавиша на них не влияет.
pub fn press(key: u16, flags: u64, text: &[u16]) {
    unsafe {
        for down in [true, false] {
            let e = CGEventCreateKeyboardEvent(null_mut(), key, down);
            if e.is_null() {
                return;
            }
            CGEventSetFlags(e, flags);
            CGEventSetIntegerValueField(e, USER_DATA, TAG);
            if !text.is_empty() {
                CGEventKeyboardSetUnicodeString(e, text.len(), text.as_ptr());
            }
            CGEventPost(1, e); // kCGSessionEventTap
            CFRelease(e);
        }
    }
}

/// Стирает `erase` символов и печатает `add`.
pub fn type_text(erase: usize, add: &str) {
    for _ in 0..erase {
        press(BACKSPACE, 0, &[]);
    }
    let mut part = Vec::with_capacity(PER_EVENT);
    for c in add.chars() {
        if part.len() + c.len_utf16() > PER_EVENT {
            press(0, 0, &part);
            part.clear();
        }
        part.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }
    if !part.is_empty() {
        press(0, 0, &part);
    }
}

/// Программа, куда сейчас идёт ввод. Смену поля внутри неё видно по клику или клавише.
pub fn focus() -> isize {
    autoreleasepool(|_| unsafe {
        let space: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: *mut AnyObject = msg_send![space, frontmostApplication];
        if app.is_null() {
            return 0;
        }
        let pid: i32 = msg_send![app, processIdentifier];
        pid as isize
    })
}

/// Клики на Mac отмечает перехват событий.
pub fn clicked() -> bool {
    false
}

/// Кладёт текст в буфер обмена. Черновики (`last == false`) помечены временными для менеджеров буфера.
pub fn copy(text: &str, last: bool) -> bool {
    autoreleasepool(|_| unsafe {
        let board: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
        let _: isize = msg_send![board, clearContents];
        let ok: bool = msg_send![board, setString: &*NSString::from_str(text), forType: ns_string!("public.utf8-plain-text")];
        if !last {
            let _: bool = msg_send![board, setString: ns_string!(""), forType: ns_string!("org.nspasteboard.TransientType")];
        }
        ok
    })
}

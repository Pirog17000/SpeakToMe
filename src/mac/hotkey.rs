// Copyright (c) Michael Susha aka Pirog, 2026
//! Удержание ⌥Space через перехват событий. Нужен доступ в «Универсальном доступе».
use super::input::{TAG, USER_DATA, press};
use super::sys::*;
use super::tray;
use crate::TAP;
use crate::typist::TOUCHED;
use objc2_foundation::{NSDictionary, NSNumber, ns_string};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use std::time::Instant;

const SPACE: u16 = 49;
const OPTION: u64 = 0x8_0000;
const MODIFIERS: u64 = 0x2_0000 | 0x4_0000 | OPTION | 0x10_0000; // Shift, Control, Option, Command

const LEFT_DOWN: u32 = 1;
const RIGHT_DOWN: u32 = 3;
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
const FLAGS_CHANGED: u32 = 12;
const KEY_CODE: u32 = 9; // kCGKeyboardEventKeycode

struct Keys {
    tap: Ref,
    since: Option<Instant>, // удержание идёт
    space: bool,            // пробел зажат и забран у программ
}

thread_local!(static KEYS: RefCell<Keys> = const { RefCell::new(Keys { tap: null_mut(), since: None, space: false }) });

/// Есть ли доступ; `ask` покажет системный запрос.
pub fn trusted(ask: bool) -> bool {
    let options = NSDictionary::from_slices(&[ns_string!("AXTrustedCheckOptionPrompt")], &[&*NSNumber::new_bool(ask)]);
    unsafe { AXIsProcessTrustedWithOptions((&raw const *options) as Ref) }
}

/// Ставит перехват в главном потоке; false: доступа ещё нет.
pub fn install() -> bool {
    let mask = [LEFT_DOWN, RIGHT_DOWN, KEY_DOWN, KEY_UP, FLAGS_CHANGED].iter().fold(0, |m, k| m | 1 << k);
    unsafe {
        let tap = CGEventTapCreate(1, 0, 0, mask, on_event, null_mut()); // события сеанса, первым, с правом забирать
        if tap.is_null() {
            return false;
        }
        let source = CFMachPortCreateRunLoopSource(null_mut(), tap, 0);
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
        CFRelease(source);
        KEYS.with_borrow_mut(|k| k.tap = tap);
    }
    true
}

/// Отпускание могло пройти мимо (блокировка экрана, поле пароля): сверяемся с самой клавиатурой.
pub fn check_released() {
    KEYS.with_borrow_mut(|k| {
        if k.since.is_some() && !unsafe { CGEventSourceKeyState(1, SPACE) } {
            k.space = false;
            k.release();
        }
    });
}

unsafe extern "C" fn on_event(_: Ref, kind: u32, event: Ref, _: Ref) -> Ref {
    let taken = KEYS.with_borrow_mut(|k| unsafe {
        if kind >= 0xFFFF_FFFE {
            CGEventTapEnable(k.tap, true); // система отключает перехват, если он промедлил
            return false;
        }
        if CGEventGetIntegerValueField(event, USER_DATA) == TAG {
            return false;
        }
        k.on_event(kind, CGEventGetIntegerValueField(event, KEY_CODE) as u16, CGEventGetFlags(event) & MODIFIERS)
    });
    if taken { null_mut() } else { event }
}

impl Keys {
    /// true: событие забрано, программы его не увидят.
    fn on_event(&mut self, kind: u32, key: u16, flags: u64) -> bool {
        match kind {
            KEY_DOWN if key == SPACE => {
                if self.space {
                    return true; // автоповтор
                }
                if flags != OPTION {
                    return false;
                }
                self.space = true;
                self.since = Some(Instant::now());
                on_main(tray::hold);
                true
            }
            KEY_UP if key == SPACE => {
                self.release();
                std::mem::take(&mut self.space)
            }
            FLAGS_CHANGED => {
                if flags & OPTION == 0 {
                    self.release();
                }
                false
            }
            KEY_DOWN | LEFT_DOWN | RIGHT_DOWN => {
                if self.since.is_some() {
                    TOUCHED.store(true, Ordering::Relaxed);
                }
                false
            }
            _ => false,
        }
    }

    fn release(&mut self) {
        if let Some(t) = self.since.take() {
            let tap = t.elapsed() < TAP;
            on_main(move || {
                tray::release(tap);
                if tap {
                    press(SPACE, OPTION, &[]); // короткое нажатие отдаём программе
                }
            });
        }
    }
}

// Copyright (c) Michael Susha aka Pirog, 2026
//! Удержание Ctrl+Space через низкоуровневый хук клавиатуры.
//!
//! RegisterHotKey не подходит: он не сообщает об отпускании и не даёт снять Ctrl. А пока Ctrl зажат, программы
//! принимают печатаемый текст за сочетания клавиш, поэтому на время диктовки Ctrl для них отпускается.
//!
//! Правило против гонок: пока Ctrl отпущен для программ, его физические события до них не доходят. Иначе
//! настоящее отпускание вклинивается между нашими нажатиями, и Ctrl теряется или залипает.
use crate::output::{TAG, TOUCHED, key, send};
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Сообщения окну: удержание началось (wparam: какие Ctrl отпустить для программ); закончилось (wparam 1: это было
/// короткое нажатие); короткое нажатие пора отдать программе.
pub const WM_HOLD: u32 = WM_APP + 1;
pub const WM_RELEASE: u32 = WM_APP + 2;
pub const WM_REPLAY: u32 = WM_APP + 3;

const CTRLS: [VIRTUAL_KEY; 2] = [VK_LCONTROL, VK_RCONTROL];

/// Нажатие короче этого возвращается программе как обычный Ctrl+Space.
pub const TAP: Duration = Duration::from_millis(250);

struct Keys {
    hwnd: HWND,
    since: Option<Instant>,   // удержание идёт
    space: bool,              // пробел зажат и забран у программ
    ctrl: usize,              // биты CTRLS: физически зажатые, но отпущенные для программ
    tap: bool,                // короткое нажатие ждёт, пока Ctrl отпустят и физически
}

thread_local!(static KEYS: RefCell<Keys> = const { RefCell::new(Keys { hwnd: HWND(std::ptr::null_mut()), since: None, space: false, ctrl: 0, tap: false }) });

/// Ставит хук; поток должен крутить цикл сообщений.
pub fn install(hwnd: HWND) -> windows::core::Result<()> {
    KEYS.with_borrow_mut(|k| k.hwnd = hwnd);
    unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(GetModuleHandleW(None)?.into()), 0)?;
        // на экране блокировки и UAC отпускания клавиш не видны: считаем, что всё отпущено
        SetWinEventHook(EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH, None, Some(desktop_switch), 0, 0, WINEVENT_OUTOFCONTEXT);
    }
    Ok(())
}

/// Отпускает Ctrl для программ (по WM_HOLD).
pub fn lift_ctrl(ctrl: usize) {
    for (i, c) in CTRLS.into_iter().enumerate() {
        if ctrl & 1 << i != 0 {
            send(&[key(c, false)]);
        }
    }
}

/// Отдаёт программе её Ctrl+Space (по WM_REPLAY).
pub fn replay_tap() {
    send(&[key(VK_LCONTROL, true), key(VK_SPACE, true), key(VK_SPACE, false), key(VK_LCONTROL, false)]);
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let e = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if e.dwExtraInfo != TAG && KEYS.with_borrow_mut(|k| k.on_key(VIRTUAL_KEY(e.vkCode as u16), down)) {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

unsafe extern "system" fn desktop_switch(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    KEYS.with_borrow_mut(|k| {
        k.release();
        k.space = false;
        k.ctrl = 0;
        k.tap = false;
    });
}

fn pressed(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}

impl Keys {
    /// true: событие забрано, программы его не увидят.
    fn on_key(&mut self, vk: VIRTUAL_KEY, down: bool) -> bool {
        match vk {
            VK_SPACE if down => {
                if self.space {
                    return true; // автоповтор
                }
                let down = CTRLS.iter().enumerate().filter(|(_, c)| pressed(**c)).fold(0, |m, (i, _)| m | 1 << i);
                if down | self.ctrl == 0 || [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(pressed) {
                    return false;
                }
                self.ctrl |= down;
                self.space = true;
                self.tap = false;
                self.since = Some(Instant::now());
                self.post(WM_HOLD, down);
                true
            }
            VK_SPACE => {
                self.release();
                std::mem::take(&mut self.space)
            }
            VK_LCONTROL | VK_RCONTROL => {
                let bit = if vk == VK_LCONTROL { 1 } else { 2 };
                let lifted = self.ctrl & bit != 0;
                if !down {
                    self.ctrl &= !bit;
                    self.release();
                }
                lifted
            }
            _ => {
                if down && self.since.is_some() {
                    TOUCHED.store(true, Ordering::Relaxed);
                } else if down {
                    self.ctrl = 0; // печатают дальше: отпускание Ctrl могло пройти мимо хука
                }
                false
            }
        }
    }

    fn release(&mut self) {
        if let Some(t) = self.since.take() {
            self.tap = t.elapsed() < TAP;
            self.post(WM_RELEASE, self.tap as usize);
        }
        if self.tap && self.ctrl == 0 {
            self.tap = false;
            self.post(WM_REPLAY, 0);
        }
    }

    fn post(&self, msg: u32, wparam: usize) {
        let _ = unsafe { PostMessageW(Some(self.hwnd), msg, WPARAM(wparam), LPARAM(0)) };
    }
}

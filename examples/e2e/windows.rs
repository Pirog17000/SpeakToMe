// Copyright (c) Michael Susha aka Pirog, 2026
//! Проверка на живой Windows в собственном окне: e2e <ru.wav>
//! 1) печать и буфер обмена; 2) хоткей запущенного SpeakToMe.exe. Если фокус ушёл из окна, тест прерывается.
use speaktome::{engine, platform, typist};

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

static CTRL_SPACE: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static PLAIN_SPACE: AtomicU32 = AtomicU32::new(0);

fn clipboard() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(13).ok().map(|h| {
            let mem = HGLOBAL(h.0);
            let s = windows::core::PCWSTR(GlobalLock(mem) as *const u16).to_string().unwrap();
            let _ = GlobalUnlock(mem);
            s
        });
        let _ = CloseClipboard();
        text
    }
}

fn text(edit: HWND) -> String {
    let mut buf = vec![0u16; 65536];
    let n = unsafe { SendMessageW(edit, WM_GETTEXT, Some(WPARAM(buf.len())), Some(LPARAM(buf.as_mut_ptr() as isize))) };
    String::from_utf16_lossy(&buf[..n.0 as usize])
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Нажатие без метки: хук принимает его за пользовательское.
fn press(vk: VIRTUAL_KEY, down: bool) {
    unsafe { keybd_event(vk.0 as u8, 0, if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP }, 0) };
}

fn ctrl() -> bool {
    unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 }
}

fn check(name: &str, ok: bool) {
    println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    if !ok {
        FAILED.store(1, Relaxed);
    }
}

fn overlay() -> bool {
    unsafe { FindWindowW(w!("SpeakToMe.Overlay"), None).is_ok() }
}

fn scenario(top: HWND, edit: HWND, wav: &str, before: Option<&str>) {
    let guard = || {
        if unsafe { GetForegroundWindow() } != top {
            press(VK_SPACE, false);
            press(VK_LCONTROL, false);
            if let Some(b) = before {
                platform::copy(top, b, true);
            }
            println!("ABORT: окно теста не в фокусе");
            std::process::exit(2);
        }
    };
    let bytes = std::fs::read(wav).unwrap();
    let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
    let pcm: Vec<f32> = bytes[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
    let models = engine::load(&engine::model_dir().unwrap()).unwrap();
    guard();

    let mut typist = typist::Typist::new();
    let mut chunks = pcm.chunks(640);
    let next = |out: &mut Vec<f32>| chunks.next().map(|c| out.extend_from_slice(c)).is_some();
    let (words, _) = engine::transcribe(&models, None, "ru", next, |w| {
        guard();
        typist.show(w);
        platform::copy(top, &w.join(" "), false);
    })
    .unwrap();
    typist.close();
    platform::copy(top, &words.join(" "), true);
    sleep(300);
    let want = words.join(" ");
    println!("{want}\nстёрто {} симв. из {}", typist.erased, want.chars().count());
    let got = text(edit);
    check("поле = расшифровка", got == format!("{want} "));
    if got != format!("{want} ") {
        println!("     поле: {got:?}");
    }
    check("буфер = расшифровка", clipboard().as_deref() == Some(&want));

    // пользователь передвинул каретку: напечатанное раньше не трогаем
    unsafe { SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(w!("").as_ptr() as isize))) };
    let ws = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    let mut typist = typist::Typist::new();
    typist.show(&ws("раз два"));
    typist.show(&ws("раз, двести"));
    sleep(200);
    check("хвост исправлен в поле", text(edit) == "раз, двести");
    typist.show(&ws("раз два"));
    typist::TOUCHED.store(true, Relaxed);
    typist.show(&ws("раз, двести три"));
    sleep(200);
    check("после касания только дописываем", text(edit) == "раз два три");

    guard();
    press(VK_LCONTROL, true);
    press(VK_SPACE, true);
    sleep(100);
    check("Ctrl отпущен для программ", !ctrl());
    check("плашки ещё нет", !overlay());
    for _ in 0..25 {
        guard();
        press(VK_SPACE, true); // автоповтор
        sleep(100);
    }
    platform::init_thread();
    if platform::Mic::open().is_ok() {
        check("плашка видна, фокус в поле", overlay() && unsafe { GetForegroundWindow() } == top);
    } else {
        println!("     микрофона нет, плашка не проверялась");
    }
    press(VK_SPACE, false);
    sleep(1500);
    check("плашка исчезла", !overlay());
    press(VK_LCONTROL, false);
    sleep(50);
    check("Ctrl не залип", !ctrl());
    check("пробелы не протекли", PLAIN_SPACE.load(Relaxed) == 0 && CTRL_SPACE.load(Relaxed) == 0);
    println!("с микрофона напечатано символов: {}", text(edit).chars().count() as i32 - 11);

    // короткие нажатия с разным порядком и зазором отпускания: гонки здесь ловились
    for i in 0..12u32 {
        guard();
        let (first, second) = if i % 2 == 0 { (VK_SPACE, VK_LCONTROL) } else { (VK_LCONTROL, VK_SPACE) };
        press(VK_LCONTROL, true);
        press(VK_SPACE, true);
        sleep(60);
        press(first, false);
        sleep((i / 2 * 3) as u64);
        press(second, false);
        sleep(300);
        let seen = (CTRL_SPACE.swap(0, Relaxed), PLAIN_SPACE.swap(0, Relaxed));
        if seen != (1, 0) || ctrl() {
            check(&format!("короткое нажатие {i}: Ctrl+Space и пробелов {seen:?}, Ctrl зажат: {}", ctrl()), false);
        }
    }
    press(VK_SPACE, true);
    press(VK_SPACE, false);
    sleep(100);
    check("короткие нажатия пройдены, обычный пробел работает", PLAIN_SPACE.load(Relaxed) == 1 && CTRL_SPACE.load(Relaxed) == 0);
}

pub fn main() {
    let wav = std::env::args().nth(1).unwrap();
    let before = clipboard();
    if before.is_none() && unsafe { CountClipboardFormats() } > 0 {
        println!("ABORT: в буфере не текст, не затираю");
        return;
    }
    unsafe {
        let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        let top = CreateWindowExW(WS_EX_TOPMOST, w!("#32770"), w!("SpeakToMe e2e"), style, 200, 200, 900, 300, None, None, None, None).unwrap();
        let edit = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32), 0, 0, 880, 260, Some(top), None, None, None).unwrap();
        let _ = SetForegroundWindow(top);
        let _ = SetFocus(Some(edit));
        let (t, e) = (top.0 as usize, edit.0 as usize);
        let saved = before.clone();
        let test = std::thread::spawn(move || {
            sleep(300);
            scenario(HWND(t as *mut _), HWND(e as *mut _), &wav, saved.as_deref());
        });
        let mut msg = MSG::default();
        while !test.is_finished() {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_SPACE.0 as usize {
                    let n = if GetKeyState(VK_CONTROL.0 as i32) < 0 { &CTRL_SPACE } else { &PLAIN_SPACE };
                    n.fetch_add(1, Relaxed);
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            sleep(1);
        }
        if let Some(b) = before {
            platform::copy(top, &b, true);
        }
    }
    std::process::exit(FAILED.load(Relaxed) as i32);
}

// Copyright (c) Michael Susha aka Pirog, 2026
//! Нужны доступ к «Универсальному доступу» и запущенный SpeakToMe. Микрофон не обязателен: без него
//! проверяются только клавиши.
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, ns_string};
use speaktome::{engine, platform, typist};
use std::ffi::c_void;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

type Ref = *mut c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    fn CGEventSetFlags(event: Ref, flags: u64);
    fn CGEventPost(tap: u32, event: Ref);
    fn CFRelease(object: Ref);
}

const SPACE: u16 = 49;
const OPTION_KEY: u16 = 58;
const OPTION: u64 = 0x8_0000;

fn press(key: u16, down: bool, flags: u64) {
    unsafe {
        let e = CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, down);
        CGEventSetFlags(e, flags);
        CGEventPost(0, e); // как от клавиатуры
        CFRelease(e);
    }
}

fn check(name: &str, ok: bool) -> bool {
    println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    ok
}

/// Обрабатывает события окна теста.
fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        objc2::rc::autoreleasepool(|_| unsafe {
            let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
            let until: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.01f64];
            let e: Option<Retained<AnyObject>> = msg_send![&*app, nextEventMatchingMask: u64::MAX, untilDate: &*until, inMode: ns_string!("kCFRunLoopDefaultMode"), dequeue: true];
            if let Some(e) = e {
                let _: () = msg_send![&*app, sendEvent: &*e];
            }
        });
    }
}

pub fn main() {
    let wav = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
    let pcm: Vec<f32> = wav[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
    let (app, view) = unsafe {
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![&*app, setActivationPolicy: 0isize];
        let _: () = msg_send![&*app, finishLaunching];
        let area = NSRect::new(NSPoint::new(200.0, 300.0), NSSize::new(800.0, 200.0));
        let window: Allocated<AnyObject> = msg_send![class!(NSWindow), alloc];
        let window: Retained<AnyObject> = msg_send![window, initWithContentRect: area, styleMask: 1usize, backing: 2usize, defer: false];
        let view: Allocated<AnyObject> = msg_send![class!(NSTextView), alloc];
        let view: Retained<AnyObject> = msg_send![view, initWithFrame: area];
        let _: () = msg_send![&*window, setContentView: &*view];
        let _: () = msg_send![&*window, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
        let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
        let _: bool = msg_send![&*window, makeFirstResponder: &*view];
        std::mem::forget(window);
        (app, view)
    };
    pump(1000);
    let active: bool = unsafe { msg_send![&*app, isActive] };
    check("окно теста в фокусе", active);
    let text = || -> String { unsafe { msg_send![&*view, string] as Retained<NSString> }.to_string() };
    let clear = || unsafe { msg_send![&*view, setString: ns_string!("")] };

    let models = engine::load(&engine::model_dir().unwrap()).unwrap();
    let mut typist = typist::Typist::new();
    let mut chunks = pcm.chunks(640);
    let next = |out: &mut Vec<f32>| chunks.next().map(|c| out.extend_from_slice(c)).is_some();
    let (words, _) = engine::transcribe(&models, None, "ru", next, |w| {
        typist.show(w);
        platform::copy(&w.join(" "), false);
        pump(5);
    })
    .unwrap();
    typist.close();
    let want = words.join(" ");
    platform::copy(&want, true);
    pump(500);
    println!("{want}");
    let mut ok = check("поле = расшифровка", text() == format!("{want} "));
    let board: Option<Retained<NSString>> = unsafe {
        let board: Retained<AnyObject> = msg_send![class!(NSPasteboard), generalPasteboard];
        msg_send![&*board, stringForType: ns_string!("public.utf8-plain-text")]
    };
    ok &= check("буфер = расшифровка", board.is_some_and(|b| b.to_string() == want));

    let _: () = clear();
    let ws = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    let mut typist = typist::Typist::new();
    typist.show(&ws("раз два"));
    typist.show(&ws("раз, двести"));
    pump(300);
    ok &= check("хвост исправлен в поле", text() == "раз, двести");
    typist.show(&ws("раз два"));
    typist::TOUCHED.store(true, Relaxed);
    typist.show(&ws("раз, двести три"));
    pump(300);
    ok &= check("после касания только дописываем", text() == "раз два три");

    // удержание: пробелы не должны дойти до поля
    let _: () = clear();
    press(OPTION_KEY, true, OPTION);
    for _ in 0..20 {
        press(SPACE, true, OPTION);
        pump(100);
    }
    press(SPACE, false, OPTION);
    press(OPTION_KEY, false, 0);
    pump(1500);
    let held = text();
    ok &= check(&format!("пробелы не протекли: {held:?}"), !held.contains('\u{a0}'));

    // короткое нажатие возвращается программе: ⌥Space печатает неразрывный пробел
    let _: () = clear();
    for _ in 0..5 {
        press(OPTION_KEY, true, OPTION);
        press(SPACE, true, OPTION);
        pump(60);
        press(SPACE, false, OPTION);
        press(OPTION_KEY, false, 0);
        pump(600);
    }
    press(SPACE, true, 0);
    press(SPACE, false, 0);
    pump(300);
    let taps = text();
    ok &= check(&format!("короткие нажатия и обычный пробел: {taps:?}"), taps == "\u{a0}\u{a0}\u{a0}\u{a0}\u{a0} ");
    std::process::exit(!ok as i32);
}

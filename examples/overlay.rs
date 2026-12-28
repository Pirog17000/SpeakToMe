// Copyright (c) Michael Susha aka Pirog, 2026
//! Плашка без микрофона, чтобы посмотреть и подстроить вид: overlay [секунд]
#[path = "../src/overlay.rs"]
mod overlay;

use std::time::{Duration, Instant};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

fn main() {
    let secs: f32 = std::env::args().nth(1).map_or(6.0, |s| s.parse().unwrap());
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let words: Vec<&str> = "Сегодня я пишу маленькую утилиту для компьютера, которая слушает микрофон и печатает текст на лету.".split(' ').collect();
    let mut o = overlay::Overlay::new("").unwrap();
    let (start, mut shown, mut frames, mut busy) = (Instant::now(), 0, 0u32, Duration::ZERO);
    while start.elapsed().as_secs_f32() < secs {
        let t = Instant::now();
        let n = ((start.elapsed().as_secs_f32() / secs * 1.2 - 0.15).max(0.0) * words.len() as f32) as usize;
        if n.min(words.len()) != shown {
            shown = n.min(words.len());
            o.text(&words[..shown].join(" "));
        }
        o.frame();
        busy += t.elapsed();
        frames += 1;
        std::thread::sleep(Duration::from_millis(15));
    }
    println!("{frames} кадров, в среднем {:?} на кадр", busy / frames);
}

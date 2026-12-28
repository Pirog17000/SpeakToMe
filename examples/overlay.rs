// Copyright (c) Michael Susha aka Pirog, 2026
//! Плашка без микрофона, чтобы посмотреть и подстроить вид: overlay [секунд]
use speaktome::platform::{Overlay, preview_pause};
use std::time::{Duration, Instant};

fn main() {
    let secs: f32 = std::env::args().nth(1).map_or(6.0, |s| s.parse().unwrap());
    let words: Vec<&str> = "Сегодня я пишу маленькую утилиту для компьютера, которая слушает микрофон и печатает текст на лету.".split(' ').collect();
    preview_pause();
    let mut o = Overlay::new("").unwrap();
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
        preview_pause();
    }
    println!("{frames} кадров, в среднем {:?} на кадр", busy / frames);
}

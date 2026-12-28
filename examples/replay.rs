// Copyright (c) Michael Susha aka Pirog, 2026
//! Прогон WAV (16 кГц, моно, s16) через движок: replay <file.wav> <ru|en> [auto]
//! С auto язык определяется сам, а указанный служит предположением.
#[path = "../src/engine.rs"]
mod engine;

use std::time::Instant;

pub fn read_wav(path: &str) -> Vec<f32> {
    let wav = std::fs::read(path).unwrap();
    let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
    wav[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pcm = read_wav(&a[1]);
    let t = Instant::now();
    let dir = engine::model_dir().unwrap();
    let models = engine::load(&dir).unwrap();
    let lid = a.get(3).map(|_| engine::load_lid(&dir).unwrap());
    let lang = if a[2] == "en" { "en" } else { "ru" };
    println!("load {:?}", t.elapsed());
    let t = Instant::now();
    let at = std::cell::Cell::new(0);
    let next = |out: &mut Vec<f32>| {
        let end = (at.get() + 640).min(pcm.len());
        out.extend_from_slice(&pcm[at.get()..end]);
        at.set(end);
        end < pcm.len()
    };
    let (words, lang) = engine::transcribe(&models, lid, lang, next, |w| println!("{:6.2} {}", at.get() as f32 / 16e3, w.join(" "))).unwrap();
    println!("= [{lang}] {}\n{:.1} s of audio in {:?}", words.join(" "), pcm.len() as f32 / 16e3, t.elapsed());
}

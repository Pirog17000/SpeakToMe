// Copyright (c) Michael Susha aka Pirog, 2026
//! Слышит ли программа микрофон: секунда записи, только уровень.
#[path = "../src/audio.rs"]
mod audio;

use std::time::Instant;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

fn main() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let t = Instant::now();
    let mic = audio::Mic::open().unwrap();
    println!("открыт за {:?}", t.elapsed());
    let (t, mut pcm) = (Instant::now(), Vec::new());
    while t.elapsed().as_millis() < 1000 {
        mic.read(&mut pcm).unwrap();
    }
    let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len().max(1) as f32).sqrt();
    let peak = pcm.iter().fold(0f32, |m, x| m.max(x.abs()));
    println!("{} отсчётов за секунду, RMS {:.1} дБ, пик {:.1} дБ", pcm.len(), 20.0 * rms.log10(), 20.0 * peak.log10());
}

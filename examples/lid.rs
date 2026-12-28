// Copyright (c) Michael Susha aka Pirog, 2026
//! Насколько рано узнаётся язык: lid <file.wav>...  (WAV 16 кГц, моно, s16)
use std::time::Instant;

fn main() {
    let read = |p: &str| std::fs::read(p).unwrap();
    let t = Instant::now();
    let mut lid = tinyasr::lid::Model::from_bytes(&read("Model/tinylid.bin")).unwrap();
    lid.set_vad(&read("Model/silero_vad.onnx")).unwrap();
    println!("load {:?}", t.elapsed());
    for path in std::env::args().skip(1) {
        let wav = read(&path);
        let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
        let pcm: Vec<f32> = wav[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        println!("{path}");
        for start in (0..pcm.len().saturating_sub(48000)).step_by(40000) {
            print!("  с {:4.1} с:", start as f32 / 16e3);
            for ms in [500, 1000, 1500, 2000, 3000] {
                let t = Instant::now();
                let r = lid.detect(&pcm[start..(start + ms * 16).min(pcm.len())], &["ru", "en"]);
                print!("  {ms}мс {} ({:.0?})", r.map_or("-".into(), |(l, p)| format!("{l} {p:.2}")), t.elapsed());
            }
            println!();
        }
    }
}

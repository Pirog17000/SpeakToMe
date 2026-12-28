// Copyright (c) Michael Susha aka Pirog, 2026
//! Кадры плашки для README, без окна: demo | ffmpeg -f rawvideo -pix_fmt rgba -s 1040x92 -r 30 -i - ...
use speaktome::pill::{FONT, HEIGHT, Pill, WIDTH};
use speaktome::platform::Text;
use speaktome::ui;
use std::io::Write;
use std::time::{Duration, Instant};

const SCALE: f32 = 2.0;
const TEXT: &str = "Hold the keys, speak, and the words appear right where you type. Fast, private, and fully offline.";

fn main() {
    ui::set_english(true);
    let (w, h) = ((WIDTH * SCALE) as usize, (HEIGHT * SCALE) as usize);
    let text = Text::new(FONT * SCALE, h);
    let words: Vec<&str> = TEXT.split(' ').collect();
    let mut pixels = vec![0u32; w * h];
    let mut pill = Pill::new(w, h, SCALE);
    pill.fill(&mut pixels);
    pill.text("", &text);
    let (start, mut shown) = (Instant::now(), 0);
    let mut out = std::io::stdout().lock();
    for frame in 0..270u32 {
        let at = frame as f32 / 30.0;
        // речь: около трёх слов в секунду, слова приходят порциями по два
        let n = (((at - 0.9).max(0.0) * 1.55) as usize * 2).min(words.len());
        if n != shown {
            shown = n;
            pill.text(&words[..n].join(" "), &text);
        }
        pill.frame(&mut pixels);
        let rgba: Vec<u8> = pixels
            .iter()
            .flat_map(|px| {
                let [b, g, r, a] = px.to_le_bytes();
                let c = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a as u32).min(255) as u8 };
                [c(r), c(g), c(b), a]
            })
            .collect();
        out.write_all(&rgba).unwrap();
        std::thread::sleep((start + Duration::from_secs(1) * (frame + 1) / 30).saturating_duration_since(Instant::now()));
    }
}

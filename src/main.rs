// Copyright (c) Michael Susha aka Pirog, 2026
//! SpeakToMe: диктовка в поле в фокусе и буфер обмена, пока зажат Ctrl+Space.
#![windows_subsystem = "windows"]

mod audio;
mod engine;
mod hotkey;
mod output;
mod overlay;
mod tray;

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// Сколько ещё слушать после отпускания, чтобы не обрезать последнее слово.
const LINGER: Duration = Duration::from_millis(200);

pub const RUN: u8 = 0;
pub const FINISH: u8 = 1;
pub const CANCEL: u8 = 2;

pub struct Job {
    pub lang: Option<&'static str>, // None: определить
    pub state: Arc<AtomicU8>,
}

/// Поток распознавания: микрофон и модель живут только во время диктовки.
fn worker(jobs: Receiver<Job>, hwnd: usize) {
    let hwnd = HWND(hwnd as *mut _);
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut last = "ru";
    for job in jobs {
        tray::done(hwnd, dictate(&job, &mut last, hwnd).err());
    }
}

fn dictate(job: &Job, last: &mut &'static str, hwnd: HWND) -> Result<(), String> {
    let mic = audio::Mic::open().map_err(|e| format!("Микрофон недоступен: {}", e.message()))?;
    let dir = engine::model_dir().ok_or("Рядом с программой нет папки Model")?;
    let models = engine::load(&dir)?;
    let lid = if job.lang.is_none() { Some(engine::load_lid(&dir)?) } else { None };
    let mut typist = output::Typist::new();
    let (mut released, mut broken) = (None, None);
    let listen = |pcm: &mut Vec<f32>| {
        if let Err(e) = mic.read(pcm) {
            broken = Some(format!("Запись прервалась: {}", e.message()));
            return false;
        }
        match job.state.load(Ordering::Relaxed) {
            RUN => true,
            CANCEL => false,
            _ => released.get_or_insert_with(Instant::now).elapsed() < LINGER,
        }
    };
    let show = |words: &[String]| {
        if job.state.load(Ordering::Relaxed) != CANCEL {
            let text = words.join(" ");
            typist.show(words);
            output::copy(hwnd, &text, false);
            tray::heard(hwnd, text);
        }
    };
    let (words, lang) = engine::transcribe(&models, lid, job.lang.unwrap_or(last), listen, show)?;
    if job.state.load(Ordering::Relaxed) != CANCEL && !words.is_empty() {
        *last = lang;
        typist.close();
        if !output::copy(hwnd, &words.join(" "), true) {
            return Err("Буфер обмена занят другой программой".into());
        }
    }
    broken.map_or(Ok(()), Err)
}

fn main() {
    let (tx, rx): (Sender<Job>, _) = channel();
    if let Err(e) = tray::run(tx, |hwnd| {
        let hwnd = hwnd.0 as usize;
        std::thread::spawn(move || worker(rx, hwnd));
    }) {
        tray::fatal(&e.message());
    }
}

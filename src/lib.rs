// Copyright (c) Michael Susha aka Pirog, 2026
//! Общая часть: ход диктовки. Микрофон, клавиши, печать и окна у каждой системы свои (`platform`).
pub mod engine;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
pub mod platform;
#[cfg(windows)]
#[path = "win/mod.rs"]
pub mod platform;
pub mod pill;
pub mod typist;
pub mod ui;

use platform::{Handle, Mic};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use ui::tr;

/// Нажатие короче этого возвращается программе как обычное.
pub const TAP: Duration = Duration::from_millis(250);
/// Сколько ещё слушать после отпускания, чтобы не обрезать последнее слово.
const LINGER: Duration = Duration::from_millis(200);

const RUN: u8 = 0;
const FINISH: u8 = 1;
const CANCEL: u8 = 2;

struct Job {
    lang: Option<&'static str>, // None: определить
    state: Arc<AtomicU8>,
}

/// Управление диктовками со стороны интерфейса.
pub struct Control {
    jobs: Sender<Job>,
    current: Option<Arc<AtomicU8>>,
    busy: usize, // диктовки, которые ещё не дописаны
    pub speech: usize,
}

impl Control {
    /// Запускает поток распознавания.
    pub fn new(handle: Handle, speech: usize) -> Control {
        let (jobs, queue) = channel();
        std::thread::spawn(move || worker(queue, handle));
        Control { jobs, current: None, busy: 0, speech }
    }

    pub fn hold(&mut self) {
        let state = Arc::new(AtomicU8::new(RUN));
        let _ = self.jobs.send(Job { lang: (self.speech > 0).then_some(ui::SPEECH[self.speech]), state: state.clone() });
        self.current = Some(state);
        self.busy += 1;
    }

    pub fn release(&mut self, tap: bool) {
        if let Some(state) = self.current.take() {
            state.store(if tap { CANCEL } else { FINISH }, Ordering::Relaxed);
        }
    }

    pub fn done(&mut self) {
        self.busy -= 1;
    }

    pub fn busy(&self) -> bool {
        self.busy > 0
    }
}

/// Микрофон и модель живут только во время диктовки.
fn worker(jobs: Receiver<Job>, handle: Handle) {
    platform::init_thread();
    let mut last = tr("ru", "en");
    for job in jobs {
        handle.done(dictate(&job, &mut last, handle).err());
    }
}

fn dictate(job: &Job, last: &mut &'static str, handle: Handle) -> Result<(), String> {
    let mic = Mic::open().map_err(|e| format!("{}: {e}", tr("Микрофон недоступен", "Microphone unavailable")))?;
    let dir = engine::model_dir().ok_or(tr("Рядом с программой нет папки Model", "The Model folder is missing next to the program"))?;
    let models = engine::load(&dir)?;
    let lid = if job.lang.is_none() { Some(engine::load_lid(&dir)?) } else { None };
    let mut typist = typist::Typist::new();
    let (mut released, mut broken) = (None, None);
    let listen = |pcm: &mut Vec<f32>| {
        if let Err(e) = mic.read(pcm) {
            broken = Some(format!("{}: {e}", tr("Запись прервалась", "Recording stopped")));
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
            handle.copy(&text, false);
            handle.heard(text);
        }
    };
    let (words, lang) = engine::transcribe(&models, lid, job.lang.unwrap_or(last), listen, show)?;
    if job.state.load(Ordering::Relaxed) != CANCEL && !words.is_empty() {
        *last = lang;
        typist.close();
        if !handle.copy(&words.join(" "), true) {
            return Err(tr("Буфер обмена занят другой программой", "The clipboard is in use by another program").into());
        }
    }
    broken.map_or(Ok(()), Err)
}

pub fn run() {
    platform::run();
}

// Copyright (c) Michael Susha aka Pirog, 2026
//! Диктовка: звук -> модель -> устоявшийся текст.
use crate::ui::tr;
use std::path::{Path, PathBuf};
use tinyasr::{Event, Models, Options, SAMPLE_RATE, Session, lid};

const THREADS: usize = 2;

/// Папка Model рядом с программой или выше (при запуске из target/), на Mac в ресурсах .app.
pub fn model_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).flat_map(|d| [d.join("Model"), d.join("Resources/Model")]).find(|d| d.is_dir())
}

pub fn load(dir: &Path) -> Result<Models, String> {
    let mut m = Models::load_file(dir.join("en-ru-uk.tzf"), dir.join("silero_vad.onnx")).map_err(|e| format!("{}: {e}", tr("Модель не загрузилась", "Could not load the model")))?;
    m.set_threads(THREADS);
    Ok(m)
}

/// Текст, который уже можно показывать: готовые предложения и открытое без последнего слова, пока его не
/// подтвердил второй проход подряд (модель слышит его не до конца и часто меняет).
#[derive(Default)]
struct Draft {
    words: Vec<String>,
    done: usize, // сколько из words окончательные
    open: Vec<String>,
}

impl Draft {
    fn apply(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Commit(ws) => {
                    self.words.truncate(self.done);
                    self.words.extend(ws.into_iter().map(|w| w.text));
                    self.done = self.words.len();
                    self.open.clear();
                }
                Event::Partial { open, .. } => {
                    let mut open: Vec<String> = open.into_iter().map(|w| w.text).collect();
                    // знак в конце ставится по тишине после обрыва звука, а не по смыслу: ждём окончательного
                    if let Some(w) = open.last_mut() {
                        w.truncate(w.trim_end_matches(['.', '…', '?', '!']).len());
                    }
                    let last = open.len().saturating_sub(1);
                    let sure = if open.last().is_some_and(|w| !w.is_empty() && self.open.get(last) == Some(w)) { open.len() } else { last };
                    self.words.truncate(self.done);
                    self.words.extend_from_slice(&open[..sure]);
                    self.open = open;
                }
                _ => {}
            }
        }
    }
}

/// Речи меньше этого мало, чтобы узнать язык.
const LANG_MIN: usize = SAMPLE_RATE as usize;
/// А после этого берём лучший ответ, даже неуверенный.
const LANG_MAX: usize = 2 * LANG_MIN;
/// Как часто спрашивать, пока язык не ясен.
const LANG_STEP: usize = LANG_MIN / 5;

pub fn load_lid(dir: &Path) -> Result<lid::Model, String> {
    let read = |name: &str| std::fs::read(dir.join(name)).map_err(|e| format!("{} {name}: {e}", tr("Не читается", "Cannot read")));
    let mut m = lid::Model::from_bytes(&read("tinylid.bin")?)?;
    m.set_vad(&read("silero_vad.onnx")?)?;
    Ok(m)
}

/// Язык речи в `pcm`; None: пока не ясно. `end`: больше звука не будет.
fn detect(lid: &lid::Model, pcm: &[f32], end: bool) -> Option<&'static str> {
    let heard = lid.speech(pcm)?.len();
    if heard < LANG_MIN && !end {
        return None;
    }
    let (lang, p) = lid.detect(pcm, &["ru", "en"])?;
    let enough = if heard >= LANG_MAX { 0.0 } else if end { 0.2 } else { 0.5 };
    (p >= enough).then_some(if lang == "en" { "en" } else { "ru" })
}

/// Распознаёт звук из `next` (дописывает новый звук; false: конец) и отдаёт каждое изменение текста в `show`.
/// С `lid` язык определяется сам, `lang` тогда только предположение: до ответа текст не показывается, а если оно
/// не сбылось, звук распознаётся заново. Возвращает окончательный текст и язык.
pub fn transcribe(models: &Models, mut lid: Option<lid::Model>, mut lang: &'static str, mut next: impl FnMut(&mut Vec<f32>) -> bool, mut show: impl FnMut(&[String])) -> Result<(Vec<String>, &'static str), String> {
    let mut session = Session::new(models, lang, Options::default())?;
    let mut draft = Draft::default();
    let (mut kept, mut asked) = (Vec::new(), 0); // весь звук, пока язык не ясен
    let mut shown = Vec::new();
    let (mut pcm, mut more) = (Vec::new(), true);
    while more {
        pcm.clear();
        more = next(&mut pcm);
        draft.apply(session.push(&pcm));
        if let Some(model) = &lid {
            kept.extend_from_slice(&pcm);
            if !more || kept.len() - asked >= LANG_STEP {
                asked = kept.len();
                let found = detect(model, &kept, !more);
                if let Some(l) = found.filter(|l| *l != lang) {
                    lang = l;
                    session = Session::new(models, lang, Options::default())?;
                    draft = Draft::default();
                    draft.apply(session.push(&kept));
                }
                if found.is_some() || !more {
                    lid = None;
                    kept = Vec::new();
                }
            }
        }
        if !more {
            draft.apply(session.finish());
        }
        if lid.is_none() && draft.words != shown {
            shown.clone_from(&draft.words);
            show(&shown);
        }
    }
    Ok((draft.words, lang))
}

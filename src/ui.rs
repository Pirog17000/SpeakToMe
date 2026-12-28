// Copyright (c) Michael Susha aka Pirog, 2026
//! Язык интерфейса и настройки.
use crate::platform;
use std::sync::atomic::{AtomicBool, Ordering};

/// Языки речи; первый: определять самой.
pub const SPEECH: [&str; 3] = ["auto", "ru", "en"];

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn tr(ru: &'static str, en: &'static str) -> &'static str {
    if english() { en } else { ru }
}

pub fn speech_names() -> [&'static str; 3] {
    [tr("Определять автоматически", "Detect automatically"), "Русский", "English"]
}

/// Что нажимать.
pub fn hint() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Удерживай ⌥Space (Option+пробел) и говори", "Hold ⌥Space (Option+Space) and speak")
    } else {
        tr("Удерживай Ctrl+Space и говори", "Hold Ctrl+Space and speak")
    }
}

/// Файл из двух слов: язык речи и язык интерфейса. Возвращает первый, второй сразу применяет.
pub fn load() -> usize {
    let text = std::fs::read_to_string(platform::settings_file()).unwrap_or_default();
    let mut words = text.split_whitespace();
    let speech = words.next().and_then(|w| SPEECH.iter().position(|s| *s == w)).unwrap_or(0);
    set_english(words.next().map_or_else(platform::system_english, |w| w == "en"));
    speech
}

/// Сохраняет выбор; ошибка уже на языке интерфейса.
pub fn save(speech: usize) -> Result<(), &'static str> {
    std::fs::write(platform::settings_file(), format!("{} {}", SPEECH[speech], tr("ru", "en")))
        .map_err(|_| tr("Выбор не сохранён: папка настроек недоступна для записи", "Not saved: the settings folder is not writable"))
}

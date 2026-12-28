// Copyright (c) Michael Susha aka Pirog, 2026
//! Печать расшифровки в поле в фокусе с правкой хвоста.
use crate::platform;
use std::sync::atomic::{AtomicBool, Ordering};

/// Пользователь нажал клавишу или кнопку мыши во время диктовки: каретка могла уйти.
pub static TOUCHED: AtomicBool = AtomicBool::new(false);

/// Держит напечатанное в поле равным расшифровке, стирая только то, что напечатал сам.
pub struct Typist {
    words: Vec<String>,
    locked: usize, // первые слова, которые уже нельзя править: после них сменился фокус или каретка
    focus: isize,
    pub erased: usize,
}

impl Typist {
    pub fn new() -> Typist {
        TOUCHED.store(false, Ordering::Relaxed);
        platform::clicked();
        Typist { words: Vec::new(), locked: 0, focus: platform::focus(), erased: 0 }
    }

    pub fn show(&mut self, target: &[String]) {
        let now = platform::focus();
        if TOUCHED.swap(false, Ordering::Relaxed) | platform::clicked() | (now != self.focus) {
            self.locked = self.words.len();
            self.focus = now;
        }
        if target.len() < self.locked {
            return;
        }
        let (erase, add) = diff(&self.words, target, self.locked);
        self.erased += erase;
        platform::type_text(erase, &add);
        self.words = target.to_vec();
    }

    /// Пробел после готового текста, чтобы следующая диктовка не слиплась с ним.
    pub fn close(&mut self) {
        if !self.words.is_empty() {
            platform::type_text(0, " ");
        }
    }
}

/// Сколько символов стереть и что допечатать, чтобы `old` стало `new`, не трогая первые `locked` слов.
fn diff(old: &[String], new: &[String], locked: usize) -> (usize, String) {
    let text = |ws: &[String]| ws.iter().enumerate().skip(locked).map(|(i, w)| if i == 0 { w.clone() } else { format!(" {w}") }).collect::<String>();
    let (old, new) = (text(old), text(new));
    let same = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).count();
    (old.chars().count() - same, new.chars().skip(same).collect())
}

#[cfg(test)]
mod tests {
    use super::diff;

    #[test]
    fn edits_only_the_changed_tail() {
        let ws = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(diff(&ws(""), &ws("Привет это"), 0), (0, "Привет это".into()));
        assert_eq!(diff(&ws("Привет это"), &ws("Привет, это"), 0), (4, ", это".into()));
        assert_eq!(diff(&ws("Привет это"), &ws("Привет, это тест"), 2), (0, " тест".into()));
        assert_eq!(diff(&ws("раз два"), &ws("раз"), 0), (4, "".into()));
    }
}

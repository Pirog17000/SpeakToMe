// Copyright (c) Michael Susha aka Pirog, 2026
//! Проверка печати, буфера и клавиш на живой системе, в собственном окне: e2e <ru.wav>
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
mod live;

fn main() {
    live::main();
}

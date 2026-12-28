# SpeakToMe

[Русская версия](README.ru.md)

Push-to-talk dictation for Windows and macOS. Hold **Ctrl+Space** (on a Mac **⌥Space**, Option+Space) and speak: the text is typed into the focused field as you talk and copied to the clipboard. Runs entirely on your computer, on the CPU. English and Russian.

## Install

Download the zip for your system from [Releases](https://github.com/Pirog17000/SpeakToMe/releases/latest). The program is not signed with a paid developer certificate, so both systems warn you on first launch.

**Windows** (10 or 11, 64-bit). Unpack anywhere and run `SpeakToMe.exe`. If SmartScreen appears, choose More info → Run anyway. A microphone icon appears in the tray.

**macOS** (13 or later, Apple Silicon and Intel).

1. Unpack, move `SpeakToMe.app` to Applications and open it. When macOS blocks it, go to System Settings → Privacy & Security and choose Open Anyway.
2. Allow the microphone and Accessibility when asked. Accessibility lets the program see the shortcut and type for you.
3. A microphone icon appears in the menu bar. After updating to a new version, remove SpeakToMe from the Accessibility list and allow it again.

## Good to know

- The speech language is detected from the first second of speech and kept until you release the keys. You can fix it in the icon menu, where you can also change the interface language and turn on starting at login.
- The newest word appears once the model has confirmed it. If the model changes its mind, the end of the text is corrected in place. After a click, a key press or a window switch, text already typed is left alone.
- A short press of the shortcut (under 0.25 s) still reaches the program you are in.
- On Windows, typing into windows that run as administrator works only if SpeakToMe runs as administrator too.
- The model is loaded only while you dictate: on Windows that is about 70 MB of memory, and under 10 MB when idle.

## Build

Windows: `cargo build --release`, then put `target\release\SpeakToMe.exe` next to `Model`.
macOS: `sh mac/bundle.sh` builds the app and the zip in `dist`.

Tools: `cargo run --example replay -- file.wav en auto` (recognition), `mic` (microphone level), `overlay` (overlay preview), `e2e` (typing and hotkey on a live system).

## License

GPL-3.0. Built on [tinyasr](https://github.com/dkaraush/tinyasr) (GPL-3.0): the unmodified engine source, commit `39021c5`, is in `vendor/tinyasr`, and its weights are in `Model`. Voice detection: [Silero VAD](https://github.com/snakers4/silero-vad) (MIT).

# SpeakToMe

[Русская версия](README.ru.md)

Push-to-talk dictation for Windows. Hold **Ctrl+Space** and speak: the text is typed into the focused field as you talk and copied to the clipboard. Runs entirely on your computer, on the CPU. English and Russian.

## Install

1. Download the zip from [Releases](https://github.com/Pirog17000/SpeakToMe/releases/latest) and unpack it anywhere.
2. Run `SpeakToMe.exe`. A microphone icon appears in the tray.

The program is not code-signed, so Windows SmartScreen may warn you on first launch. Requires 64-bit Windows 10 or 11.

## Good to know

- The speech language is detected from the first second of speech and kept until you release the keys. You can fix it in the tray menu, where you can also change the interface language and turn on starting with Windows.
- The newest word appears once the model has confirmed it. If the model changes its mind, the end of the text is corrected in place. After a click, a key press or a window switch, text already typed is left alone.
- A short Ctrl+Space (under 0.25 s) still reaches the program you are in.
- Typing into windows that run as administrator works only if SpeakToMe runs as administrator too.
- The model is loaded only while you dictate: about 70 MB of memory then, under 10 MB when idle.

## Build

```
cargo build --release
copy target\release\SpeakToMe.exe .
```

Tools: `cargo run --example replay -- file.wav en auto` (recognition), `mic` (microphone level), `overlay` (overlay preview), `e2e` (typing and hotkey on a live system).

## License

GPL-3.0. Built on [tinyasr](https://github.com/dkaraush/tinyasr) (GPL-3.0): the unmodified engine source, commit `39021c5`, is in `vendor/tinyasr`, and its weights are in `Model`. Voice detection: [Silero VAD](https://github.com/snakers4/silero-vad) (MIT).

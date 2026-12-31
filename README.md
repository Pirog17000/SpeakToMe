<h1 align="center">SpeakToMe</h1>

<p align="center">
  Hold the keys, speak, and the text appears right where you type.<br>
  Offline dictation for Windows and macOS, powered by <a href="https://huggingface.co/alesha-pro/TinyASR-RU-IT">TinyASR-RU-IT by alesha-pro</a>.
</p>

<p align="center">
  <img src="docs/demo.webp" width="520" alt="The dictation overlay: recognized text runs through a pill with an animated gradient border">
</p>

<p align="center">
  <a href="https://github.com/Pirog17000/SpeakToMe/releases/latest"><b>Download</b></a> · <a href="README.ru.md">Русская версия</a>
</p>

| | Windows 10, 11 | macOS 13+ |
|---|---|---|
| **Hold to dictate** | `Ctrl` + `Space` | `⌥ Option` + `Space` |

- **Private.** Speech is recognized on your computer, on the CPU. Nothing is sent anywhere.
- **Live.** Text is typed into the focused field as you talk and copied to the clipboard.
- **English and Russian.** The language is detected from the first second of speech. English tech terms inside Russian speech are usually written in Latin script.
- **Light.** The model is loaded only while you dictate. On Windows that takes about 70 MB of memory, and under 10 MB when idle.

## Install

Download the zip for your system from [Releases](https://github.com/Pirog17000/SpeakToMe/releases/latest). The program is not signed with a paid developer certificate, so both systems warn you on first launch.

**Windows** (64-bit). Unpack anywhere and run `SpeakToMe.exe`. If SmartScreen appears, choose More info → Run anyway. A microphone icon appears in the tray.

**macOS** (Apple Silicon and Intel).

1. Unpack, move `SpeakToMe.app` to Applications and open it. When macOS blocks it, go to System Settings → Privacy & Security and choose Open Anyway.
2. Allow the microphone and Accessibility when asked. Accessibility lets the program see the shortcut and type for you.
3. A microphone icon appears in the menu bar. After updating to a new version, remove SpeakToMe from the Accessibility list and allow it again.

## Good to know

- The icon menu sets the speech language, the interface language and starting at login.
- The speech language stays the same until you release the keys.
- The newest word appears once the model has confirmed it. If the model changes its mind, the end of the text is corrected in place. After a click, a key press or a window switch, text already typed is left alone.
- A short press of the shortcut (under 0.25 s) still reaches the program you are in.
- On Windows, typing into windows that run as administrator works only if SpeakToMe runs as administrator too.

## Model and credits

Speech is recognized by **[TinyASR-RU-IT](https://huggingface.co/alesha-pro/TinyASR-RU-IT) by [alesha-pro](https://huggingface.co/alesha-pro)**, a version of TinyASR by Telegram fine-tuned for conversational Russian and mixed Russian-English tech speech. SpeakToMe is an independent app and is not affiliated with either.

- Model: [alesha-pro/TinyASR-RU-IT](https://huggingface.co/alesha-pro/TinyASR-RU-IT) on Hugging Face
- Base model: [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR)
- Engine source: [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr), commit `39021c5`, unmodified, in `vendor/tinyasr`
- Try the base model in the browser: [web demo](https://dkaraush.github.io/tinyasr/web/)

The files in `Model` are the authors' weights, only unpacked:

| File | What it does | License |
|---|---|---|
| `en-ru-uk.tzf` | Speech recognition ([TinyASR-RU-IT](https://huggingface.co/alesha-pro/TinyASR-RU-IT) by alesha-pro) | [Apache-2.0](Model/en-ru-uk.LICENSE) |
| `tinylid.bin` | Language detection (tinylid, part of TinyASR) | GPL-3.0 |
| `silero_vad.onnx` | Tells speech from silence ([Silero VAD](https://github.com/snakers4/silero-vad)), required by TinyASR | MIT |

## Build

Requires [Rust](https://rustup.rs).

- **Windows:** `cargo build --release`, then put `target\release\SpeakToMe.exe` next to `Model`.
- **macOS:** `sh mac/bundle.sh` builds the app and the zip in `dist`.

Tools: `cargo run --example replay -- file.wav en auto` (recognition), `mic` (microphone level), `overlay` (overlay preview), `demo` (frames for the picture above), `e2e` (typing and shortcut on a live system).

## License

[GPL-3.0](LICENSE)

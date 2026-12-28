// Copyright (c) Michael Susha aka Pirog, 2026
//! Микрофон по умолчанию через WASAPI: 16 кГц моно f32, ресемплинг делает сама Windows.
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const RATE: u32 = 16_000;
/// Запас буфера (100 нс): переживает загрузку модели и самый долгий проход распознавания.
const BUFFER: i64 = 3 * 10_000_000;

pub struct Mic {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    ready: HANDLE,
}

impl Mic {
    /// Открывает микрофон и сразу начинает запись. COM на потоке должен быть инициализирован.
    pub fn open() -> Result<Mic, String> {
        Self::start().map_err(|e| e.message())
    }

    fn start() -> windows::core::Result<Mic> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IAudioClient = devices.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)?;
            let format = WAVEFORMATEX {
                wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
                nChannels: 1,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * 4,
                nBlockAlign: 4,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None)?;
            let capture = client.GetService()?;
            let mic = Mic { client, capture, ready: CreateEventW(None, false, false, None)? };
            mic.client.SetEventHandle(mic.ready)?;
            mic.client.Start()?;
            Ok(mic)
        }
    }

    /// Ждёт новый звук (не дольше 50 мс) и дописывает в `out` всё накопленное.
    pub fn read(&self, out: &mut Vec<f32>) -> Result<(), String> {
        self.drain(out).map_err(|e| e.message())
    }

    fn drain(&self, out: &mut Vec<f32>) -> windows::core::Result<()> {
        unsafe {
            WaitForSingleObject(self.ready, 50);
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    out.resize(out.len() + frames as usize, 0.0);
                } else {
                    out.extend_from_slice(std::slice::from_raw_parts(data as *const f32, frames as usize));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}

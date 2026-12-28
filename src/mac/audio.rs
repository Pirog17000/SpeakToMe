// Copyright (c) Michael Susha aka Pirog, 2026
//! Микрофон по умолчанию через AudioQueue: 16 кГц моно f32, ресемплинг делает сама macOS.
use crate::ui::tr;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::ns_string;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

const RATE: f64 = 16_000.0;
const BUFFERS: usize = 6;
const BUFFER_BYTES: u32 = 800 * 4; // 50 мс

#[repr(C)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    packet_bytes: u32,
    packet_frames: u32,
    frame_bytes: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut c_void,
    bytes: u32,
    // дальше поля, которые нам не нужны
}

type Queue = *mut c_void;
type Callback = unsafe extern "C" fn(*mut c_void, Queue, *mut Buffer, *const c_void, u32, *const c_void);

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewInput(format: *const Format, callback: Callback, user: *mut c_void, run_loop: *mut c_void, mode: *mut c_void, flags: u32, queue: *mut Queue) -> i32;
    fn AudioQueueAllocateBuffer(queue: Queue, bytes: u32, buffer: *mut *mut Buffer) -> i32;
    fn AudioQueueEnqueueBuffer(queue: Queue, buffer: *mut Buffer, packets: u32, descriptions: *const c_void) -> i32;
    fn AudioQueueStart(queue: Queue, at: *const c_void) -> i32;
    fn AudioQueueStop(queue: Queue, now: u8) -> i32;
    fn AudioQueueDispose(queue: Queue, now: u8) -> i32;
}

#[derive(Default)]
struct Heard {
    pcm: Mutex<Vec<f32>>,
    ready: Condvar,
}

pub struct Mic {
    queue: Queue,
    heard: Box<Heard>, // на него смотрит очередь
}

unsafe extern "C" fn on_audio(user: *mut c_void, queue: Queue, buffer: *mut Buffer, _: *const c_void, _: u32, _: *const c_void) {
    unsafe {
        let heard = &*(user as *const Heard);
        let samples = std::slice::from_raw_parts((*buffer).data as *const f32, (*buffer).bytes as usize / 4);
        heard.pcm.lock().unwrap().extend_from_slice(samples);
        heard.ready.notify_one();
        AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null()); // при остановке вернёт ошибку, это нормально
    }
}

fn ok(status: i32) -> Result<(), String> {
    if status == 0 { Ok(()) } else { Err(format!("AudioQueue {status}")) }
}

/// 0: ещё не спрашивали, 1 и 2: запрещено, 3: разрешено.
fn permission() -> isize {
    unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: ns_string!("soun")] }
}

/// Показывает системный запрос на доступ к микрофону, если его ещё не было.
pub fn ask_permission() {
    if permission() == 0 {
        let answer = block2::RcBlock::new(|_: objc2::runtime::Bool| {});
        let _: () = unsafe { msg_send![class!(AVCaptureDevice), requestAccessForMediaType: ns_string!("soun"), completionHandler: &*answer] };
    }
}

impl Mic {
    /// Открывает микрофон и сразу начинает запись.
    pub fn open() -> Result<Mic, String> {
        if matches!(permission(), 1 | 2) {
            return Err(tr("разреши его в Системных настройках → Конфиденциальность", "allow it in System Settings → Privacy & Security").into());
        }
        let device: *mut AnyObject = unsafe { msg_send![class!(AVCaptureDevice), defaultDeviceWithMediaType: ns_string!("soun")] };
        if device.is_null() {
            return Err(tr("он не подключён", "none is connected").into());
        }
        let format = Format {
            rate: RATE,
            id: u32::from_be_bytes(*b"lpcm"),
            flags: 1 | 8, // float, упакованный
            packet_bytes: 4,
            packet_frames: 1,
            frame_bytes: 4,
            channels: 1,
            bits: 32,
            reserved: 0,
        };
        let heard = Box::new(Heard::default());
        let mut queue = null_mut();
        unsafe {
            ok(AudioQueueNewInput(&format, on_audio, (&raw const *heard) as *mut c_void, null_mut(), null_mut(), 0, &mut queue))?;
            let mic = Mic { queue, heard };
            for _ in 0..BUFFERS {
                let mut buffer = null_mut();
                ok(AudioQueueAllocateBuffer(queue, BUFFER_BYTES, &mut buffer))?;
                ok(AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null()))?;
            }
            ok(AudioQueueStart(queue, std::ptr::null()))?;
            Ok(mic)
        }
    }

    /// Ждёт новый звук (не дольше 50 мс) и дописывает в `out` всё накопленное.
    pub fn read(&self, out: &mut Vec<f32>) -> Result<(), String> {
        let pcm = self.heard.pcm.lock().unwrap();
        let (mut pcm, _) = self.heard.ready.wait_timeout_while(pcm, Duration::from_millis(50), |p| p.is_empty()).unwrap();
        out.append(&mut pcm);
        Ok(())
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            AudioQueueStop(self.queue, 1); // ждёт последнего вызова on_audio
            AudioQueueDispose(self.queue, 1);
        }
    }
}

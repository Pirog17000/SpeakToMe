// Copyright (c) Michael Susha aka Pirog, 2026
//! Функции macOS на C, нужные остальным модулям, и вызовы в главном потоке.
use std::ffi::c_void;

pub type Ref = *mut c_void;
pub type TapCallback = unsafe extern "C" fn(proxy: Ref, kind: u32, event: Ref, user: Ref) -> Ref;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, callback: TapCallback, user: Ref) -> Ref;
    pub fn CGEventTapEnable(tap: Ref, on: bool);
    pub fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    pub fn CGEventKeyboardSetUnicodeString(event: Ref, len: usize, text: *const u16);
    pub fn CGEventGetFlags(event: Ref) -> u64;
    pub fn CGEventSetFlags(event: Ref, flags: u64);
    pub fn CGEventGetIntegerValueField(event: Ref, field: u32) -> i64;
    pub fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
    pub fn CGEventPost(tap: u32, event: Ref);
    pub fn CGEventSourceKeyState(source: i32, key: u16) -> bool;
    pub fn AXIsProcessTrustedWithOptions(options: Ref) -> bool;

    pub fn CGColorSpaceCreateDeviceRGB() -> Ref;
    pub fn CGColorSpaceRelease(space: Ref);
    pub fn CGBitmapContextCreate(data: Ref, w: usize, h: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
    pub fn CGBitmapContextGetData(context: Ref) -> Ref;
    pub fn CGBitmapContextCreateImage(context: Ref) -> Ref;
    pub fn CGContextRelease(context: Ref);
    pub fn CGImageRelease(image: Ref);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFRunLoopCommonModes: Ref;
    pub static kCFRunLoopDefaultMode: Ref;
    pub fn CFMachPortCreateRunLoopSource(allocator: Ref, port: Ref, order: isize) -> Ref;
    pub fn CFRunLoopGetMain() -> Ref;
    pub fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
    pub fn CFRunLoopRunInMode(mode: Ref, seconds: f64, one: u8) -> i32;
    pub fn CFRelease(object: Ref);
}

#[repr(C)]
struct DispatchQueue([u8; 0]);

unsafe extern "C" {
    pub fn malloc_zone_pressure_relief(zone: Ref, goal: usize) -> usize;
    static _dispatch_main_q: DispatchQueue;
    fn dispatch_async_f(queue: *const DispatchQueue, context: Ref, work: unsafe extern "C" fn(Ref));
}

// классы Objective-C из этих библиотек ищутся по имени
#[link(name = "AppKit", kind = "framework")]
#[link(name = "AVFoundation", kind = "framework")]
#[link(name = "QuartzCore", kind = "framework")]
#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// Выполнит `f` в главном потоке, когда он освободится.
pub fn on_main(f: impl FnOnce() + Send + 'static) {
    unsafe extern "C" fn call(f: Ref) {
        let f = unsafe { Box::from_raw(f as *mut Box<dyn FnOnce() + Send>) };
        objc2::rc::autoreleasepool(|_| f());
    }
    let f: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, Box::into_raw(f).cast(), call) };
}

/// Пауза между кадрами для examples/overlay: даёт системе показать окно.
pub fn preview_pause() {
    use objc2::{class, msg_send, runtime::AnyObject};
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![app, setActivationPolicy: 1isize];
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.015, 0);
    }
}

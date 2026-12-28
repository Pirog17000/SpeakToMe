// Copyright (c) Michael Susha aka Pirog, 2026
//! Окно плашки внизу экрана. Не берёт фокус и клики, видно поверх полноэкранных программ.
use super::sys::*;
use crate::pill::{BOTTOM, FONT, HEIGHT, Pill, Raster, WIDTH};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString, ns_string};

/// Картинка в памяти: BGRA, цвет умножен на прозрачность.
struct Canvas {
    context: Ref,
    len: usize,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Option<Canvas> {
        unsafe {
            let space = CGColorSpaceCreateDeviceRGB();
            let context = CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, w * 4, space, 2 | 2 << 12); // premultipliedFirst, little endian
            CGColorSpaceRelease(space);
            (!context.is_null()).then_some(Canvas { context, len: w * h })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(CGBitmapContextGetData(self.context).cast(), self.len) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe { CGContextRelease(self.context) };
    }
}

/// Шрифт плашки.
pub struct Text {
    style: Retained<NSDictionary<NSString, AnyObject>>,
    height: usize,
}

impl Text {
    pub fn new(size: f32, height: usize) -> Text {
        unsafe {
            let font: Retained<AnyObject> = msg_send![class!(NSFont), systemFontOfSize: size as f64];
            let white: Retained<AnyObject> = msg_send![class!(NSColor), whiteColor];
            Text { style: NSDictionary::from_slices(&[ns_string!("NSFont"), ns_string!("NSColor")], &[&*font, &*white]), height }
        }
    }

    fn size(&self, text: &NSString) -> NSSize {
        unsafe { msg_send![text, sizeWithAttributes: &*self.style] }
    }
}

impl Raster for Text {
    fn width(&self, text: &str) -> f32 {
        self.size(&NSString::from_str(text)).width as f32
    }

    fn draw(&self, text: &str) -> (Vec<u8>, usize) {
        let text = NSString::from_str(text);
        let size = self.size(&text);
        let w = size.width.ceil() as usize + 2;
        let Some(mut canvas) = Canvas::new(w, self.height) else { return (Vec::new(), 0) };
        unsafe {
            let cls = class!(NSGraphicsContext);
            let to: Retained<AnyObject> = msg_send![cls, graphicsContextWithCGContext: canvas.context as *mut CGContext, flipped: false];
            let _: () = msg_send![cls, saveGraphicsState];
            let _: () = msg_send![cls, setCurrentContext: &*to];
            let at = NSPoint::new(0.0, (self.height as f64 - size.height) / 2.0);
            let _: () = msg_send![&*text, drawAtPoint: at, withAttributes: &*self.style];
            let _: () = msg_send![cls, restoreGraphicsState];
        }
        (canvas.pixels().iter().map(|px| (*px >> 24) as u8).collect(), w)
    }
}

/// Для проверки типов аргумента в Objective-C.
#[repr(C)]
struct CGContext([u8; 0]);
unsafe impl objc2::RefEncode for CGContext {
    const ENCODING_REF: objc2::Encoding = objc2::Encoding::Pointer(&objc2::Encoding::Struct("CGContext", &[]));
}

pub struct Overlay {
    window: Retained<AnyObject>,
    layer: Retained<AnyObject>,
    canvas: Canvas,
    text: Text,
    pill: Pill,
}

impl Overlay {
    /// Только из главного потока.
    pub fn new(text: &str) -> Option<Overlay> {
        unsafe {
            let screen: Option<Retained<AnyObject>> = msg_send![class!(NSScreen), mainScreen]; // где активное окно
            let screen = screen?;
            let area: NSRect = msg_send![&*screen, visibleFrame];
            let scale: f64 = msg_send![&*screen, backingScaleFactor];
            let size = NSSize::new((WIDTH as f64).min(area.size.width), HEIGHT as f64);
            let corner = NSPoint::new(area.origin.x + (area.size.width - size.width) / 2.0, area.origin.y + BOTTOM as f64);

            let window: Allocated<AnyObject> = msg_send![class!(NSPanel), alloc];
            let style = 1usize << 7; // без рамки, не активирует программу
            let window: Retained<AnyObject> = msg_send![window, initWithContentRect: NSRect::new(corner, size), styleMask: style, backing: 2usize, defer: false];
            let clear: Retained<AnyObject> = msg_send![class!(NSColor), clearColor];
            let _: () = msg_send![&*window, setReleasedWhenClosed: false];
            let _: () = msg_send![&*window, setHidesOnDeactivate: false];
            let _: () = msg_send![&*window, setOpaque: false];
            let _: () = msg_send![&*window, setBackgroundColor: &*clear];
            let _: () = msg_send![&*window, setHasShadow: false];
            let _: () = msg_send![&*window, setIgnoresMouseEvents: true];
            let _: () = msg_send![&*window, setLevel: 25isize]; // как меню в строке меню
            let _: () = msg_send![&*window, setCollectionBehavior: 1usize | 1 << 4 | 1 << 8]; // на всех столах и поверх полноэкранных
            let view: Retained<AnyObject> = msg_send![&*window, contentView];
            let _: () = msg_send![&*view, setWantsLayer: true];
            let layer: Retained<AnyObject> = msg_send![&*view, layer];
            let _: () = msg_send![&*layer, setContentsScale: scale];

            let (w, h) = ((size.width * scale) as usize, (size.height * scale) as usize);
            let mut canvas = Canvas::new(w, h)?;
            let pill = Pill::new(w, h, scale as f32);
            pill.fill(canvas.pixels());
            let mut o = Overlay { window, layer, canvas, text: Text::new(FONT * scale as f32, h), pill };
            o.text(text);
            o.frame();
            let _: () = msg_send![&*o.window, orderFrontRegardless];
            Some(o)
        }
    }

    pub fn text(&mut self, text: &str) {
        self.pill.text(text, &self.text);
    }

    pub fn frame(&mut self) {
        let opacity = self.pill.frame(self.canvas.pixels());
        unsafe {
            let image = CGBitmapContextCreateImage(self.canvas.context);
            let _: () = msg_send![&*self.layer, setContents: image as *mut AnyObject];
            CGImageRelease(image);
            let _: () = msg_send![&*self.window, setAlphaValue: opacity as f64];
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let _: () = unsafe { msg_send![&*self.window, close] };
    }
}

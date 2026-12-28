// Copyright (c) Michael Susha aka Pirog, 2026
//! Окно плашки внизу экрана. Не берёт фокус и клики.
use crate::pill::{BOTTOM, FONT, HEIGHT, Pill, Raster, WIDTH};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

pub struct Overlay {
    hwnd: HWND,
    canvas: Canvas,
    text: Text,
    size: SIZE,
    corner: POINT,
    pill: Pill,
}

/// Картинка в памяти, в которую может рисовать GDI.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    len: usize,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Result<Canvas> {
        unsafe {
            let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());
            Ok(Canvas { dc, bitmap, bits: bits.cast(), len: (w * h) as usize })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// Шрифт плашки.
pub struct Text {
    font: HFONT,
    height: i32,
}

impl Text {
    pub fn new(size: f32, height: usize) -> Text {
        let font = unsafe { CreateFontW(-size as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI")) };
        Text { font, height: height as i32 }
    }

    fn size(&self, dc: HDC, text: &[u16]) -> SIZE {
        let mut size = SIZE::default();
        unsafe {
            SelectObject(dc, self.font.into());
            let _ = GetTextExtentPoint32W(dc, text, &mut size);
        }
        size
    }
}

impl Raster for Text {
    fn width(&self, text: &str) -> f32 {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let size = self.size(dc, &text.encode_utf16().collect::<Vec<_>>());
            let _ = DeleteDC(dc);
            size.cx as f32
        }
    }

    fn draw(&self, text: &str) -> (Vec<u8>, usize) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let w = self.width(text) as i32 + 2;
        let Ok(mut canvas) = Canvas::new(w, self.height) else { return (Vec::new(), 0) };
        let size = self.size(canvas.dc, &units);
        unsafe {
            SetTextColor(canvas.dc, COLORREF(0xFFFFFF));
            SetBkMode(canvas.dc, TRANSPARENT);
            let _ = TextOutW(canvas.dc, 0, (self.height - size.cy) / 2, &units);
            let _ = GdiFlush();
        }
        (canvas.pixels().iter().map(|px| *px as u8).collect(), w as usize)
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.font.into()) };
    }
}

impl Overlay {
    pub fn new(text: &str) -> Result<Overlay> {
        unsafe {
            let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let scale = dpi as f32 / 96.0;
            let area = info.rcWork;
            let size = SIZE { cx: ((WIDTH * scale) as i32).min(area.right - area.left), cy: (HEIGHT * scale) as i32 };
            let corner = POINT { x: (area.left + area.right - size.cx) / 2, y: area.bottom - size.cy - (BOTTOM * scale) as i32 };

            let font = Text::new(FONT * scale, size.cy as usize);
            let mut canvas = Canvas::new(size.cx, size.cy)?;
            let pill = Pill::new(size.cx as usize, size.cy as usize, scale);
            pill.fill(canvas.pixels());

            let class = w!("SpeakToMe.Overlay");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), lpszClassName: class, ..Default::default() });
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let hwnd = CreateWindowExW(style, class, None, WS_POPUP, corner.x, corner.y, size.cx, size.cy, None, None, None, None)?;

            let mut o = Overlay { hwnd, canvas, text: font, size, corner, pill };
            o.text(text);
            o.frame();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(o)
        }
    }

    pub fn text(&mut self, text: &str) {
        self.pill.text(text, &self.text);
    }

    pub fn frame(&mut self) {
        let opacity = self.pill.frame(self.canvas.pixels());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (opacity * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&self.corner), Some(&self.size), Some(self.canvas.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

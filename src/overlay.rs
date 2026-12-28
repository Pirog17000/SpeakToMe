// Copyright (c) Michael Susha aka Pirog, 2026
//! Плашка внизу экрана на время диктовки: текст бегущей строкой и градиент по рамке. Не берёт фокус и клики.
use std::f32::consts::PI;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

// размеры при 100 % масштабе
const WIDTH: f32 = 520.0;
const HEIGHT: f32 = 46.0;
const BORDER: f32 = 2.5;
const BOTTOM: f32 = 40.0;
const FONT: f32 = 18.0;

const BACK: [f32; 3] = [22.0, 22.0, 27.0];
const BACK_ALPHA: f32 = 0.95;
const TEXT: f32 = 240.0;
const HINT: f32 = 140.0;
/// Цвета градиента по кругу рамки.
const COLORS: [[f32; 3]; 3] = [[64.0, 156.0, 255.0], [176.0, 92.0, 255.0], [255.0, 92.0, 138.0]];
const TURNS_PER_SEC: f32 = 0.4;
const FADE_SEC: f32 = 0.15;
/// Ширина мягкой кромки, которой проявляется текст.
const SOFT: f32 = 60.0;
/// Как быстро строка догоняет речь (1/с): меньше — плавнее, но больше отставание.
const CHASE: f32 = 5.0;
/// Рисуется только конец текста: начало давно уехало.
const TAIL_CHARS: usize = 200;

/// Пиксель рамки: место в буфере, покрытие рамкой и фоном, положение вдоль контура 0..1.
struct Edge {
    at: usize,
    ring: f32,
    back: f32,
    pos: f32,
}

pub struct Overlay {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    bits: *mut u32,
    size: SIZE,
    corner: POINT,
    back: Vec<f32>,
    edges: Vec<Edge>,
    born: Instant,
    line: Line,
}

/// Бегущая строка. Координаты в пикселях от начала всего текста.
#[derive(Default)]
struct Line {
    ink: Vec<u8>, // покрытие буквами, строки по `ink_w`
    ink_w: usize,
    from: f32,  // где начинается `ink`
    width: f32, // длина всего текста
    seen: f32,  // докуда текст проявлен
    speed: f32,
    hint: bool,
    drawn: Option<Instant>,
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

            let class = w!("SpeakToMe.Overlay");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), lpszClassName: class, ..Default::default() });
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let hwnd = CreateWindowExW(style, class, None, WS_POPUP, corner.x, corner.y, size.cx, size.cy, None, None, None, None)?;

            let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let font = CreateFontW(-(FONT * scale) as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
            SelectObject(dc, bitmap.into());

            let (back, edges) = shape(size, BORDER * scale);
            let mut o = Overlay { hwnd, dc, bitmap, font, bits: bits.cast(), size, corner, back, edges, born: Instant::now(), line: Line::default() };
            o.fill();
            o.text(text);
            o.frame();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(o)
        }
    }

    fn fill(&mut self) {
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, self.back.len()) };
        for (px, cover) in pixels.iter_mut().zip(&self.back) {
            let a = cover * BACK_ALPHA;
            *px = pack(BACK.map(|c| c * a), a);
        }
    }

    /// Новый текст строки; пустой: подсказка. Проявится и подъедет он сам, по кадрам.
    pub fn text(&mut self, text: &str) {
        let hint = text.is_empty();
        let text = if hint { "Слушаю" } else { text };
        let skip = text.chars().count().saturating_sub(TAIL_CHARS);
        let cut = text.char_indices().skip(skip).find(|(i, c)| *i == 0 || *c == ' ').map_or(0, |(i, _)| i);
        let (head, tail): (Vec<u16>, Vec<u16>) = (text[..cut].encode_utf16().collect(), text[cut..].encode_utf16().collect());
        let l = &mut self.line;
        unsafe {
            let dc = CreateCompatibleDC(None);
            let font = SelectObject(dc, self.font.into());
            let (mut before, mut size) = (SIZE::default(), SIZE::default());
            let _ = GetTextExtentPoint32W(dc, &head, &mut before);
            let _ = GetTextExtentPoint32W(dc, &tail, &mut size);
            let (w, h) = (size.cx + 2, self.size.cy);
            let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            if let Ok(bitmap) = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(dc, bitmap.into());
                SetTextColor(dc, COLORREF(0xFFFFFF));
                SetBkMode(dc, TRANSPARENT);
                let _ = TextOutW(dc, 0, (h - size.cy) / 2, &tail);
                let _ = GdiFlush();
                l.ink = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize).iter().map(|px| *px as u8).collect();
                l.ink_w = w as usize;
                l.from = before.cx as f32;
                l.width = (before.cx + size.cx) as f32;
                SelectObject(dc, old);
                let _ = DeleteObject(bitmap.into());
            }
            SelectObject(dc, font);
            let _ = DeleteDC(dc);
        }
        if hint || l.hint {
            (l.seen, l.speed) = (if hint { f32::MAX } else { 0.0 }, 0.0);
        }
        l.hint = hint;
    }

    /// Двигает строку и рисует её между скруглениями.
    fn draw_line(&mut self) {
        let (w, h) = (self.size.cx as usize, self.size.cy as usize);
        let soft = SOFT * h as f32 / HEIGHT;
        let l = &mut self.line;
        let dt = l.drawn.replace(Instant::now()).map_or(0.0, |t| t.elapsed().as_secs_f32().min(0.05));
        // пружина без колебаний: скорость меняется плавно, даже когда слова приходят рывками
        let end = l.width + soft;
        if l.hint {
            l.seen = end;
        } else {
            l.speed += (CHASE * CHASE * (end - l.seen) - 2.0 * CHASE * l.speed) * dt;
            l.seen += l.speed * dt;
        }
        let (left, room) = (h / 2, w - h / 2 * 2);
        let over = l.seen.min(l.width) - room as f32;
        let scroll = if over < 0.0 { over / 2.0 } else { over }; // короткий текст по центру, длинный едет
        let ink = if l.hint { HINT } else { TEXT };
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, w * h) };
        // по высоте рамка не задевается
        let rows = h / 6..h - h / 6;
        for x in 0..room {
            let at = x as f32 + scroll;
            let melt = if over > 0.0 { 1.0 - (1.0 - x as f32 / soft).max(0.0) * (over / soft).min(1.0) } else { 1.0 };
            let show = ((l.seen - at) / soft).clamp(0.0, 1.0) * melt;
            let (col, part) = ((at - l.from).floor(), (at - l.from).rem_euclid(1.0));
            let pick = |y: usize, c: f32| if c >= 0.0 && (c as usize) < l.ink_w { l.ink[y * l.ink_w + c as usize] as f32 / 255.0 } else { 0.0 };
            for y in rows.clone() {
                let t = (pick(y, col) * (1.0 - part) + pick(y, col + 1.0) * part) * show;
                let a = BACK_ALPHA * (1.0 - t);
                pixels[y * w + left + x] = pack(BACK.map(|c| c * a + ink * t), a + t);
            }
        }
    }

    /// Следующий кадр: строка и рамка.
    pub fn frame(&mut self) {
        self.draw_line();
        let age = self.born.elapsed().as_secs_f32();
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.size.cx * self.size.cy) as usize) };
        for e in &self.edges {
            let at = (e.pos - age * TURNS_PER_SEC).rem_euclid(1.0) * COLORS.len() as f32;
            let (i, mix) = (at as usize % COLORS.len(), at.fract());
            let (from, to) = (COLORS[i], COLORS[(i + 1) % COLORS.len()]);
            let back = e.back * BACK_ALPHA * (1.0 - e.ring);
            pixels[e.at] = pack([0, 1, 2].map(|c| (from[c] + (to[c] - from[c]) * mix) * e.ring + BACK[c] * back), e.ring + back);
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: ((age / FADE_SEC).min(1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&self.corner), Some(&self.size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteObject(self.font.into());
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Цвет, уже умноженный на прозрачность, в BGRA.
fn pack(rgb: [f32; 3], a: f32) -> u32 {
    let [r, g, b] = rgb.map(|c| c.min(255.0) as u32);
    ((a * 255.0) as u32) << 24 | r << 16 | g << 8 | b
}

/// Покрытие каждого пикселя фоном пилюли и список пикселей её рамки.
fn shape(size: SIZE, border: f32) -> (Vec<f32>, Vec<Edge>) {
    let (w, h) = (size.cx as f32, size.cy as f32);
    let r = h / 2.0 - 1.0;
    let half = w / 2.0 - 1.0 - r; // половина прямого участка
    let length = 4.0 * half + 2.0 * PI * r;
    let (mut back, mut edges) = (Vec::with_capacity((size.cx * size.cy) as usize), Vec::new());
    for at in 0..(size.cx * size.cy) as usize {
        let x = (at as i32 % size.cx) as f32 + 0.5 - w / 2.0;
        let y = (at as i32 / size.cx) as f32 + 0.5 - h / 2.0;
        let dx = x - x.clamp(-half, half);
        let d = dx.hypot(y) - r; // расстояние до контура, внутри < 0
        let cover = (0.5 - d).clamp(0.0, 1.0);
        let ring = (0.5 - (d + border / 2.0).abs() + border / 2.0).clamp(0.0, 1.0);
        back.push(cover);
        if ring > 0.0 {
            // по часовой стрелке от левого верхнего угла
            let along = if dx > 0.0 {
                2.0 * half + r * (y.atan2(dx) + PI / 2.0)
            } else if dx < 0.0 {
                4.0 * half + PI * r + r * ((-y).atan2(-dx) + PI / 2.0)
            } else if y < 0.0 {
                x + half
            } else {
                3.0 * half + PI * r - x
            };
            edges.push(Edge { at, ring, back: cover, pos: along / length });
        }
    }
    (back, edges)
}

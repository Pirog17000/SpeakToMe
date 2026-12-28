// Copyright (c) Michael Susha aka Pirog, 2026
//! Плашка диктовки: текст бегущей строкой и градиент по рамке. Рисует в память, окна делает система.
use crate::ui::tr;
use std::f32::consts::PI;
use std::time::Instant;

// размеры при 100 % масштабе
pub const WIDTH: f32 = 520.0;
pub const HEIGHT: f32 = 46.0;
const BORDER: f32 = 2.5;
pub const BOTTOM: f32 = 40.0;
pub const FONT: f32 = 18.0;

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

/// Рисование текста средствами системы.
pub trait Raster {
    fn width(&self, text: &str) -> f32;
    /// Покрытие буквами одной строки во всю высоту плашки, текст посередине; и ширина картинки.
    fn draw(&self, text: &str) -> (Vec<u8>, usize);
}

/// Пиксель рамки: место в буфере, покрытие рамкой и фоном, положение вдоль контура 0..1.
struct Edge {
    at: usize,
    ring: f32,
    back: f32,
    pos: f32,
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

/// Пиксели: BGRA, цвет умножен на прозрачность.
pub struct Pill {
    w: usize,
    h: usize,
    back: Vec<f32>,
    edges: Vec<Edge>,
    born: Instant,
    line: Line,
}

impl Pill {
    pub fn new(w: usize, h: usize, scale: f32) -> Pill {
        let (back, edges) = shape(w, h, BORDER * scale);
        Pill { w, h, back, edges, born: Instant::now(), line: Line::default() }
    }

    /// Фон; один раз перед первым кадром.
    pub fn fill(&self, pixels: &mut [u32]) {
        for (px, cover) in pixels.iter_mut().zip(&self.back) {
            let a = cover * BACK_ALPHA;
            *px = pack(BACK.map(|c| c * a), a);
        }
    }

    /// Новый текст строки; пустой: подсказка. Проявится и подъедет он сам, по кадрам.
    pub fn text(&mut self, text: &str, raster: &impl Raster) {
        let hint = text.is_empty();
        let text = if hint { tr("Слушаю", "Listening") } else { text };
        let skip = text.chars().count().saturating_sub(TAIL_CHARS);
        let cut = text.char_indices().skip(skip).find(|(i, c)| *i == 0 || *c == ' ').map_or(0, |(i, _)| i);
        let l = &mut self.line;
        l.from = if cut > 0 { raster.width(&text[..cut]) } else { 0.0 };
        l.width = l.from + raster.width(&text[cut..]);
        (l.ink, l.ink_w) = raster.draw(&text[cut..]);
        if hint || l.hint {
            (l.seen, l.speed) = (0.0, 0.0);
        }
        l.hint = hint;
    }

    /// Следующий кадр: строка и рамка. Возвращает непрозрачность всей плашки.
    pub fn frame(&mut self, pixels: &mut [u32]) -> f32 {
        self.draw_line(pixels);
        let age = self.born.elapsed().as_secs_f32();
        for e in &self.edges {
            let at = (e.pos - age * TURNS_PER_SEC).rem_euclid(1.0) * COLORS.len() as f32;
            let (i, mix) = (at as usize % COLORS.len(), at.fract());
            let (from, to) = (COLORS[i], COLORS[(i + 1) % COLORS.len()]);
            let back = e.back * BACK_ALPHA * (1.0 - e.ring);
            pixels[e.at] = pack([0, 1, 2].map(|c| (from[c] + (to[c] - from[c]) * mix) * e.ring + BACK[c] * back), e.ring + back);
        }
        (age / FADE_SEC).min(1.0)
    }

    /// Двигает строку и рисует её между скруглениями.
    fn draw_line(&mut self, pixels: &mut [u32]) {
        let (w, h) = (self.w, self.h);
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
}

/// Цвет, уже умноженный на прозрачность, в BGRA.
fn pack(rgb: [f32; 3], a: f32) -> u32 {
    let [r, g, b] = rgb.map(|c| c.min(255.0) as u32);
    ((a * 255.0) as u32) << 24 | r << 16 | g << 8 | b
}

/// Покрытие каждого пикселя фоном пилюли и список пикселей её рамки.
fn shape(width: usize, height: usize, border: f32) -> (Vec<f32>, Vec<Edge>) {
    let (w, h) = (width as f32, height as f32);
    let r = h / 2.0 - 1.0;
    let half = w / 2.0 - 1.0 - r; // половина прямого участка
    let length = 4.0 * half + 2.0 * PI * r;
    let (mut back, mut edges) = (Vec::with_capacity(width * height), Vec::new());
    for at in 0..width * height {
        let x = (at % width) as f32 + 0.5 - w / 2.0;
        let y = (at / width) as f32 + 0.5 - h / 2.0;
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

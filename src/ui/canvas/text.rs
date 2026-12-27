use super::*;
use crate::ui::icons::Icon;
use ab_glyph::{Font, FontRef, ScaleFont, VariableFont, point};
use std::collections::HashMap;
struct Bitmap {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    advance: f32,
    mask: Vec<u8>,
}
pub struct Fonts {
    regular: FontRef<'static>,
    medium: FontRef<'static>,
    cache: HashMap<(char, i32, bool), Bitmap>,
    pub(in crate::ui) icons: HashMap<(Icon, i32, Color), Vec<u8>>,
}

impl Default for Fonts {
    fn default() -> Self {
        let mut regular =
            FontRef::try_from_slice(include_bytes!("../../../assets/AdwaitaSans.ttf"))
                .expect("embedded font");
        regular.set_variation(b"wght", 430.);
        let mut medium = regular.clone();
        medium.set_variation(b"wght", 625.);
        Self {
            regular,
            medium,
            cache: HashMap::with_capacity(640),
            icons: Default::default(),
        }
    }
}

impl Fonts {
    pub fn advance(&mut self, ch: char, size: i32, scale: f32) -> f32 {
        self.glyph(ch, (size as f32 * scale).round() as i32, false)
            .advance
            / scale
    }
    fn glyph(&mut self, c: char, px: i32, bold: bool) -> &Bitmap {
        let font = if bold { &self.medium } else { &self.regular };
        let c = if c.is_control() { ' ' } else { c };
        // Bound memory even for processes with many distinct Unicode names.
        if self.cache.len() > 8192 {
            self.cache.clear();
        }
        self.cache.entry((c, px, bold)).or_insert_with(|| {
            let height = px as f32 * font.height_unscaled() / font.units_per_em().unwrap_or(2048.);
            let scaled = font.as_scaled(height);
            let mut glyph = scaled.scaled_glyph(c);
            if glyph.id.0 == 0 {
                glyph = scaled.scaled_glyph('�');
            }
            let advance = scaled.h_advance(glyph.id);
            glyph.position = point(0., 0.);
            let mut bitmap = Bitmap {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                advance,
                mask: Vec::new(),
            };
            if let Some(shape) = font.outline_glyph(glyph) {
                let b = shape.px_bounds();
                bitmap.x = b.min.x as i32;
                bitmap.y = b.min.y as i32;
                bitmap.w = b.width() as i32;
                bitmap.h = b.height() as i32;
                bitmap.mask.resize((bitmap.w * bitmap.h) as usize, 0);
                shape.draw(|x, y, v| {
                    bitmap.mask[y as usize * bitmap.w as usize + x as usize] =
                        (v * 255.).round() as u8
                });
            }
            bitmap
        })
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub struct TextStyle {
    size: i32,
    bold: bool,
    align: Align,
}
impl TextStyle {
    pub fn new(size: i32, bold: bool, align: Align) -> Self {
        Self { size, bold, align }
    }
}

impl Fonts {
    fn fit(&mut self, s: &str, px: i32, bold: bool, w: f32) -> (f32, usize, bool) {
        let mut width = 0.;
        let mut take = s.len();
        let mut ellipsis = false;
        for (i, ch) in s.char_indices() {
            let next = width + self.glyph(ch, px, bold).advance;
            if next > w + 0.1 {
                ellipsis = true;
                take = i;
                width += self.glyph('…', px, bold).advance;
                for (idx, ch) in s[..i].char_indices().rev() {
                    if width <= w {
                        break;
                    }
                    width -= self.glyph(ch, px, bold).advance;
                    take = idx;
                }
                break;
            }
            width = next;
        }

        (width, take, ellipsis)
    }
}

impl Canvas<'_> {
    pub fn advance(&mut self, ch: char, size: i32) -> f32 {
        self.fonts.advance(ch, size, self.scale)
    }
    pub fn measure(&mut self, s: &str, size: i32, bold: bool) -> i32 {
        let px = self.px(size);
        let width: f32 = s
            .chars()
            .map(|c| self.fonts.glyph(c, px, bold).advance)
            .sum();
        (width / self.scale).ceil() as i32
    }

    pub fn text(&mut self, r: Rect, s: &str, style: TextStyle, c: Color) {
        let TextStyle { size, bold, align } = style;
        if r.w < 2 || r.h < 1 || s.is_empty() || r.bottom() < 0 || r.y >= self.size.h {
            return;
        }
        let px = self.px(size);
        let left = self.px(r.x);
        let right = self.px(r.right());
        let w = (right - left) as f32;
        let (width, take, ellipsis) = self.fonts.fit(s, px, bold, w);
        let mut x = left as f32
            + match align {
                Align::Left => 0.,
                Align::Center => (w - width) * 0.5,
                Align::Right => w - width,
            };
        let baseline = (self.px(r.mid()) as f32 + px as f32 * 0.36).round() as i32;
        let clip = rect(left, 0, right - left, self.pix.height() as i32);
        let mut run = TextRun {
            stride: self.pix.width() as i32,
            buffer: self.pix.data_mut(),
            clip,
            baseline,
            ink: [c as u8, (c >> 8) as u8, (c >> 16) as u8],
        };
        for ch in s[..take].chars().chain(ellipsis.then_some('…')) {
            let g = self.fonts.glyph(ch, px, bold);
            run.draw(g, x);
            x += g.advance;
        }
    }
    pub fn left(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, TextStyle::new(px, false, Align::Left), c);
    }
    pub fn strong(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, TextStyle::new(px, true, Align::Left), c);
    }
    pub fn right(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, TextStyle::new(px, false, Align::Right), c);
    }
    pub fn center(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, TextStyle::new(px, true, Align::Center), c);
    }
    pub fn wrap(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        let mut start = 0;
        let mut width = 0;
        let mut y = r.y;
        for (i, ch) in s.char_indices() {
            width += self.measure(&s[i..i + ch.len_utf8()], px, false);
            if width > r.w || ch == '\n' {
                self.left(r.with_y(y, px + 6), s[start..i].trim(), px, c);
                y += px + 6;
                if y + px > r.bottom() {
                    return;
                }
                start = i;
                width = px;
            }
        }
        self.left(r.with_y(y, px + 6), s[start..].trim(), px, c);
    }
}

struct TextRun<'a> {
    stride: i32,
    buffer: &'a mut [u8],
    clip: Rect,
    baseline: i32,
    ink: [u8; 3],
}

impl TextRun<'_> {
    fn draw(&mut self, g: &Bitmap, x: f32) {
        let (left, right, height) = (self.clip.x, self.clip.right(), self.clip.h);
        let (baseline, ink, stride, buffer) =
            (self.baseline, self.ink, self.stride, &mut self.buffer);
        let ox = x.round() as i32 + g.x;
        let oy = baseline + g.y;
        let x0 = ox.max(left).max(0);
        let x1 = (ox + g.w).min(right).min(stride);
        if x1 <= x0 {
            return;
        }
        for y in oy.max(0)..(oy + g.h).min(height) {
            let start = ((y - oy) * g.w + (x0 - ox)) as usize;
            let end = start + (x1 - x0) as usize;
            let row =
                &mut buffer[((y * stride + x0) * 4) as usize..((y * stride + x1) * 4) as usize];
            for (p, &mask) in row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&g.mask[start..end])
            {
                if mask == 0 {
                    continue;
                }
                let a = u32::from(mask) + 1;
                for i in 0..3 {
                    p[i] = ((u32::from(ink[i]) * a + u32::from(p[i]) * (256 - a)) >> 8) as u8;
                }
            }
        }
    }
}

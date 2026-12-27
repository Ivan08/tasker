//! CPU rendering into the compositor's XRGB8888 buffer. The same byte order
//! works on little-endian X11 and Wayland, with no intermediate RGBA frame.
use super::icons::Icon;
use ab_glyph::{Font, FontRef, ScaleFont, VariableFont, point};
use std::collections::HashMap;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn mid(self) -> i32 {
        self.y + self.h / 2
    }
    pub fn cx(self) -> i32 {
        self.x + self.w / 2
    }
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn inset(self, x: i32, y: i32) -> Self {
        rect(self.x + x, self.y + y, self.w - 2 * x, self.h - 2 * y)
    }
    pub fn with_x(self, x: i32, w: i32) -> Self {
        rect(x, self.y, w, self.h)
    }
    pub fn with_y(self, y: i32, h: i32) -> Self {
        rect(self.x, y, self.w, h)
    }
}

pub type Color = u32;
pub fn mix(a: Color, b: Color, amount: f32) -> Color {
    let n = (amount.clamp(0., 1.) * 256.) as u32;
    let channel = |mask| ((a & mask) * (256 - n) + (b & mask) * n) >> 8 & mask;
    channel(0xff00ff) | channel(0x00ff00)
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub light: bool,
    pub bg: Color,
    pub surface: Color,
    pub raised: Color,
    pub hover: Color,
    pub border: Color,
    pub rule: Color,
    pub text: Color,
    pub label: Color,
    pub muted: Color,
    pub subtle: Color,
    pub accent: Color,
    pub active: Color,
    pub blue: Color,
    pub violet: Color,
    pub orange: Color,
    pub green: Color,
    pub pink: Color,
    pub red: Color,
}
impl Theme {
    pub fn new(light: bool) -> Self {
        if light {
            Self {
                light,
                bg: 0xf0f3f8,
                surface: 0xffffff,
                raised: 0xf6f8fc,
                hover: 0xebf0f7,
                border: 0xd9e0eb,
                rule: 0xe9edf4,
                text: 0x182338,
                label: 0x40516a,
                muted: 0x596c86,
                subtle: 0x8292a8,
                accent: 0x126ad9,
                active: 0xe2efff,
                blue: 0x007ed6,
                violet: 0x7d52d2,
                orange: 0xc07908,
                green: 0x008661,
                pink: 0xce437c,
                red: 0xca354a,
            }
        } else {
            Self {
                light,
                bg: 0x11151d,
                surface: 0x191e28,
                raised: 0x202633,
                hover: 0x252e3d,
                border: 0x303947,
                rule: 0x252d39,
                text: 0xe8edf6,
                label: 0xbac6d8,
                muted: 0x94a4bc,
                subtle: 0x71819b,
                accent: 0x70afff,
                active: 0x233d60,
                blue: 0x55bbff,
                violet: 0xb199ff,
                orange: 0xffbb60,
                green: 0x51d5a5,
                pink: 0xf788b4,
                red: 0xff8288,
            }
        }
    }
}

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
    icons: HashMap<(Icon, i32, Color), Vec<u8>>,
}

impl Default for Fonts {
    fn default() -> Self {
        let mut regular = FontRef::try_from_slice(include_bytes!("../../assets/AdwaitaSans.ttf"))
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

pub struct Canvas<'a> {
    pub(super) pix: PixmapMut<'a>,
    pub(super) fonts: &'a mut Fonts,
    pub(super) motion: super::motion::Motion,
    // Reused for all plots in a full frame. Only moving edges are retained.
    pub(super) plot_raster: Vec<u8>,
    pub scale: f32,
    pub size: Rect,
    pub t: Theme,
}

impl<'a> Canvas<'a> {
    pub fn new(
        buf: &'a mut [u8],
        w: u32,
        h: u32,
        scale: f32,
        fonts: &'a mut Fonts,
        theme: Theme,
    ) -> Self {
        let pix = PixmapMut::from_bytes(buf, w, h).expect("buffer matches surface");
        Self {
            pix,
            fonts,
            t: theme,
            motion: Default::default(),
            plot_raster: Vec::new(),
            scale,
            size: rect(
                0,
                0,
                (w as f32 / scale).round() as i32,
                (h as f32 / scale).round() as i32,
            ),
        }
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn paint(c: Color, alpha: u8) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color_rgba8(c as u8, (c >> 8) as u8, (c >> 16) as u8, alpha);
        paint
    }
    pub(super) fn physical(&self, r: Rect) -> Rect {
        let w = self.pix.width() as i32;
        let h = self.pix.height() as i32;
        let x = self.px(r.x).clamp(0, w);
        let y = self.px(r.y).clamp(0, h);
        rect(
            x,
            y,
            self.px(r.right()).clamp(x, w) - x,
            self.px(r.bottom()).clamp(y, h) - y,
        )
    }
    pub fn fill(&mut self, r: Rect, c: Color) {
        let r = self.physical(r);
        if r.w == 0 || r.h == 0 {
            return;
        }
        let stride = self.pix.width() as usize;
        let color = tiny_skia::PremultipliedColorU8::from_rgba(
            c as u8,
            (c >> 8) as u8,
            (c >> 16) as u8,
            255,
        )
        .unwrap();
        let data = &mut self.pix.pixels_mut()[r.y as usize * stride..r.bottom() as usize * stride];
        if r.w as usize == stride {
            data.fill(color);
        } else {
            for row in data.chunks_exact_mut(stride) {
                row[r.x as usize..r.right() as usize].fill(color);
            }
        }
    }
    pub fn tint(&mut self, r: Rect, c: Color, alpha: u8) {
        let x = self.px(r.x);
        let y = self.px(r.y);
        if let Some(bounds) = tiny_skia::Rect::from_xywh(
            x as f32,
            y as f32,
            (self.px(r.right()) - x) as f32,
            (self.px(r.bottom()) - y) as f32,
        ) {
            let mut paint = Self::paint(c, alpha);
            paint.anti_alias = false;
            self.pix
                .fill_rect(bounds, &paint, Transform::identity(), None);
        }
    }
    pub fn fill_path(&mut self, path: &Path, c: Color, alpha: u8) {
        self.pix.fill_path(
            path,
            &Self::paint(c, alpha),
            FillRule::Winding,
            Transform::from_scale(self.scale, self.scale),
            None,
        );
    }
    pub fn stroke(&mut self, path: &Path, c: Color, width: f32) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pix.stroke_path(
            path,
            &Self::paint(c, 255),
            &stroke,
            Transform::from_scale(self.scale, self.scale),
            None,
        );
    }
    pub fn dot(&mut self, x: i32, y: i32, r: f32, c: Color) {
        if let Some(circle) = PathBuilder::from_circle(x as f32, y as f32, r) {
            self.fill_path(&circle, c, 255);
        }
    }
    pub fn round(&mut self, r: Rect, rad: i32, c: Color) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let d = rad.min(r.w / 2).min(r.h / 2) as f32;
        if d < 1. {
            self.fill(r, c);
            return;
        }
        let (x, y, w, h) = (r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32);
        let k = d * 0.448;
        let mut b = PathBuilder::new();
        b.move_to(x + d, y);
        b.line_to(w - d, y);
        b.cubic_to(w - k, y, w, y + k, w, y + d);
        b.line_to(w, h - d);
        b.cubic_to(w, h - k, w - k, h, w - d, h);
        b.line_to(x + d, h);
        b.cubic_to(x + k, h, x, h - k, x, h - d);
        b.line_to(x, y + d);
        b.cubic_to(x, y + k, x + k, y, x + d, y);
        b.close();
        if let Some(path) = b.finish() {
            self.fill_path(&path, c, 255);
        }
    }
    pub fn panel(&mut self, r: Rect, rad: i32, bg: Color, edge: Color) {
        if r.w < rad * 2 + 2 || r.h < rad * 2 + 2 || rad <= 1 {
            self.round(r, rad, edge);
            self.round(r.inset(1, 1), rad - 1, bg);
            return;
        }
        // Only the four corners need anti-aliasing. Draw the body once.
        let bounds = self.physical(r);
        let inner = self.physical(r.inset(1, 1));
        if bounds.w < 5 || bounds.h < 5 {
            return;
        }
        let radius = self.px(rad).max(1).min(bounds.w / 2).min(bounds.h / 2);
        let stride = self.pix.width() as usize;
        let pixels = self.pix.data_mut().as_chunks_mut::<4>().0;
        let edge = edge | 0xff00_0000;
        let bg = bg | 0xff00_0000;
        let outline = (inner.x - bounds.x).max(1).min(radius);
        for y in bounds.y..bounds.bottom() {
            let row = &mut pixels[(y as usize * stride + bounds.x as usize)..][..bounds.w as usize];
            let dy = (y - bounds.y).min(bounds.bottom() - 1 - y);
            if dy >= radius {
                let left = (inner.x - bounds.x).max(1) as usize;
                let right = (inner.right() - bounds.x).clamp(left as i32, bounds.w - 1) as usize;
                row[..left].fill(edge.to_le_bytes());
                row[left..right].fill(bg.to_le_bytes());
                row[right..].fill(edge.to_le_bytes());
                continue;
            }
            let inside = y >= inner.y && y < inner.bottom() && dy > 0;
            row[radius as usize..(bounds.w - radius) as usize]
                .fill(if inside { bg } else { edge }.to_le_bytes());
            let cy = (radius - dy) as f32 - 0.5;
            for x in 0..radius {
                let cx = (radius - x) as f32 - 0.5;
                let coverage = radius as f32 + 0.5 - (cx * cx + cy * cy).sqrt();
                if coverage <= 0. {
                    continue;
                }
                let color = if inside {
                    mix(edge, bg, coverage - outline as f32) | 0xff00_0000
                } else {
                    edge
                };
                for col in [x, bounds.w - 1 - x] {
                    let p = &mut row[col as usize];
                    *p = if coverage >= 1. {
                        color
                    } else {
                        mix(u32::from_le_bytes(*p), color, coverage) | 0xff00_0000
                    }
                    .to_le_bytes();
                }
            }
        }
    }
    pub fn icon(&mut self, icon: Icon, r: Rect, color: Color) {
        let side = self.px(r.w.min(r.h));
        let x = self.px(r.cx()) - side / 2;
        let y = self.px(r.mid()) - side / 2;
        let stride = self.pix.width() as i32;
        if !(8..=64).contains(&side)
            || x < 0
            || y < 0
            || x + side > stride
            || y + side > self.pix.height() as i32
            || icon == Icon::Mark
        {
            self.vector_icon(icon, r, color);
            return;
        }
        let key = (icon, side, color);
        if !self.fonts.icons.contains_key(&key) {
            if self.fonts.icons.len() >= 160 {
                self.fonts.icons.clear()
            }
            let mut data = vec![0; (side * side * 4) as usize];
            let mut icon_layer =
                Canvas::new(&mut data, side as u32, side as u32, 1., self.fonts, self.t);
            icon_layer.vector_icon(icon, icon_layer.size, color);
            self.fonts.icons.insert(key, data);
        }
        let data = &self.fonts.icons[&key];
        let dest = self.pix.data_mut().as_chunks_mut::<4>().0;
        for (dy, src) in data
            .as_chunks::<4>()
            .0
            .chunks_exact(side as usize)
            .enumerate()
        {
            let start = ((y + dy as i32) * stride + x) as usize;
            for (p, s) in dest[start..start + side as usize].iter_mut().zip(src) {
                if s[3] == 0 {
                    continue;
                }
                let a = 255 - u32::from(s[3]);
                for i in 0..3 {
                    p[i] = (u32::from(s[i]) + (u32::from(p[i]) * a + 127) / 255) as u8;
                }
            }
        }
    }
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
    pub fn text(&mut self, r: Rect, s: &str, size: i32, bold: bool, align: Align, c: Color) {
        if r.w < 2 || r.h < 1 || s.is_empty() || r.bottom() < 0 || r.y >= self.size.h {
            return;
        }
        let px = self.px(size);
        let left = self.px(r.x);
        let right = self.px(r.right());
        let w = (right - left) as f32;
        let mut width = 0.;
        let mut take = s.len();
        let mut ellipsis = false;
        for (i, ch) in s.char_indices() {
            let next = width + self.fonts.glyph(ch, px, bold).advance;
            if next > w + 0.1 {
                ellipsis = true;
                take = i;
                width += self.fonts.glyph('…', px, bold).advance;
                for (idx, ch) in s[..i].char_indices().rev() {
                    if width <= w {
                        break;
                    }
                    width -= self.fonts.glyph(ch, px, bold).advance;
                    take = idx;
                }
                break;
            }
            width = next;
        }
        let mut x = left as f32
            + match align {
                Align::Left => 0.,
                Align::Center => (w - width) * 0.5,
                Align::Right => w - width,
            };
        let baseline = (self.px(r.mid()) as f32 + px as f32 * 0.36).round() as i32;
        let stride = self.pix.width() as i32;
        let height = self.pix.height() as i32;
        let buffer = self.pix.data_mut();
        let ink = [c as u8, (c >> 8) as u8, (c >> 16) as u8];
        for ch in s[..take].chars().chain(ellipsis.then_some('…')) {
            let g = self.fonts.glyph(ch, px, bold);
            let ox = x.round() as i32 + g.x;
            let oy = baseline + g.y;
            x += g.advance;
            let x0 = ox.max(left).max(0);
            let x1 = (ox + g.w).min(right).min(stride);
            if x1 <= x0 {
                continue;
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
    pub fn left(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, px, false, Align::Left, c);
    }
    pub fn strong(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, px, true, Align::Left, c);
    }
    pub fn right(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, px, false, Align::Right, c);
    }
    pub fn center(&mut self, r: Rect, s: &str, px: i32, c: Color) {
        self.text(r, s, px, true, Align::Center, c);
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

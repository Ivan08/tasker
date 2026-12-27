//! CPU rendering into the compositor's XRGB8888 buffer. The same byte order
//! works on little-endian X11 and Wayland, with no intermediate RGBA frame.
mod panel;
mod text;
mod theme;

pub use text::{Align, Fonts, TextStyle};
pub use theme::*;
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
    pub(super) fn px(&self, n: i32) -> i32 {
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
}

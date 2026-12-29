use super::*;

impl App {
    pub fn tick(&mut self, now: Instant) {
        self.load_services();
        if self.frozen && !self.hold_rows() {
            self.rebuild();
        }
        if self.notice.as_ref().is_some_and(|n| n.expires <= now) {
            self.notice = None;
            self.dirty = true;
        }
        if !self.input.tooltip
            && self.has_tip()
            && now.saturating_duration_since(self.input.last_move) >= Duration::from_millis(650)
        {
            self.input.tooltip = true;
            self.dirty = true;
        }
    }
    pub(super) fn has_tip(&self) -> bool {
        self.input
            .hover
            .and_then(|i| self.hits.get(i))
            .is_some_and(|h| !h.tip.is_empty())
    }
    pub fn deadline(&self) -> Option<Instant> {
        let tip = (!self.input.tooltip && self.has_tip())
            .then(|| self.input.last_move + Duration::from_millis(650));
        self.notice
            .as_ref()
            .map(|n| n.expires)
            .into_iter()
            .chain(tip)
            .min()
    }
    pub fn animation_deadline(&self) -> Option<Instant> {
        self.motion.deadline()
    }
    pub fn animate(&mut self, buffer: &mut [u8], w: u32, slot: usize) -> Vec<Rect> {
        self.motion.scroll(buffer, w, Instant::now(), slot)
    }
    pub fn needs_paint(&self) -> bool {
        self.dirty || self.load_dirty
    }

    pub(super) fn load_only(&self) -> bool {
        self.load_dirty && !self.dirty
    }

    pub fn paint(&mut self, buffer: &mut [u8], w: u32, h: u32, scale: f32) {
        let mut fonts = self.fonts.take().unwrap();
        if !self.maximized && !self.views.prefs.mini {
            self.views.prefs.size = (
                (w as f32 / scale).round() as i32,
                (h as f32 / scale).round() as i32,
            );
        }
        let mut canvas = Canvas::new(
            buffer,
            w,
            h,
            self.logical_scale(w, h, scale),
            &mut fonts,
            Theme::new(self.light).palette(self.views.prefs.palette),
        );
        let animate = self.ready && !self.paused && self.dialog.is_none();
        canvas.motion = std::mem::take(&mut self.motion);
        canvas
            .motion
            .start(animate.then_some(self.snap.at), self.interval);
        self.size = canvas.size;
        self.paint_scale = canvas.scale;
        self.ranges.clear();
        self.hits.clear();
        if self.is_mini() {
            self.draw_mini(&mut canvas);
        } else if !self.load_only() {
            self.render(&mut canvas);
        }
        self.overlays(&mut canvas);
        canvas
            .motion
            .finish_frame(canvas.pix.data_mut(), w, Instant::now());
        self.motion = canvas.motion;
        self.fonts = Some(fonts);
        self.input.hover = self.hovered();
        self.dirty = false;
        self.load_dirty = false;
    }
    pub fn logical_scale(&self, w: u32, h: u32, scale: f32) -> f32 {
        (scale * self.zoom)
            .min(w as f32 / self.minimum().0 as f32)
            .min(h as f32 / self.minimum().1 as f32)
            .max(0.25)
    }
}
pub fn draw_icon(buf: &mut [u8], side: u32) {
    buf.fill(0);
    let mut fonts = Fonts::default();
    let mut canvas = Canvas::new(buf, side, side, 1., &mut fonts, Theme::new(false));
    canvas.icon(Icon::Mark, rect(0, 0, side as i32, side as i32), 0);
}

pub fn icon_pixels() -> Vec<u32> {
    let mut pixels = Vec::new();
    for size in [16u32, 32, 48, 64, 128] {
        let mut buf = vec![0; (size * size * 4) as usize];
        draw_icon(&mut buf, size);
        pixels.extend([size, size]);
        // EWMH uses straight ARGB, wl_shm uses premultiplied ARGB.
        pixels.extend(buf.as_chunks::<4>().0.iter().map(|&px| {
            let alpha = px[3] as u32;
            if alpha == 0 || alpha == 255 {
                return u32::from_le_bytes(px);
            }
            let channel = |byte: u8| (byte as u32 * 255 + alpha / 2) / alpha;
            alpha << 24 | channel(px[2]) << 16 | channel(px[1]) << 8 | channel(px[0])
        }));
    }
    pixels
}

pub fn draw_cursor(buf: &mut [u8]) {
    let mut fonts = Fonts::default();
    let mut canvas = Canvas::new(buf, 24, 24, 1., &mut fonts, Theme::new(false));
    let mut path = tiny_skia::PathBuilder::new();
    path.move_to(2., 2.);
    for &(x, y) in &[
        (2., 19.),
        (7., 14.),
        (11., 22.),
        (14., 20.),
        (10., 13.),
        (17., 13.),
    ] {
        path.line_to(x, y);
    }
    path.close();
    if let Some(p) = path.finish() {
        canvas.stroke(&p, 0x181818, 2.2);
        canvas.fill_path(&p, 0xffffff, 255);
    }
}

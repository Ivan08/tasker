//! Each sample produces a narrow raster for the portion occupied by each
//! curve. Between samples only scroll these rasters, at most once per pixel.
//! Values in labels are live. The leading edge reveals the last measured
//! interval, so scrolling never has to predict the next reading.
use super::*;

#[derive(Default)]
pub(super) struct Motion {
    strips: Vec<Strip>,
    end: Option<Instant>,
    next: Option<Instant>,
}

pub(super) struct Strip {
    pub r: Rect,
    pub raster: Vec<u8>,
    pub extra: usize,
    pub pixels_per_sec: f64,
    pub columns: Vec<usize>,
    pub grid: Color,
    pub background: Color,
    pub offset: usize,
    // Both wl_shm buffers are seeded from the same full frame. Track
    // positions separately so slow mini charts avoid redundant copies.
    pub synced: [usize; 2],
    pub covered: Vec<Rect>,
}

impl Strip {
    fn offset_at(&self, end: Instant, now: Instant) -> usize {
        let left = end.saturating_duration_since(now).as_secs_f64();
        self.extra
            .saturating_sub((left * self.pixels_per_sec).round() as usize)
    }
    fn copy(&self, buffer: &mut [u8], stride: usize) {
        let r = self.r;
        let width = r.w as usize;
        let pitch = (width + self.extra) * 4;
        let dst = &mut buffer[r.y as usize * stride..r.bottom() as usize * stride];
        let start = r.x as usize * 4;
        let bg = (self.background | 0xff00_0000).to_le_bytes();
        let grid = (self.grid | 0xff00_0000).to_le_bytes();
        for (y, (src, dst)) in self
            .raster
            .chunks_exact(pitch)
            .zip(dst.chunks_exact_mut(stride))
            .enumerate()
        {
            let row = &mut dst[start..start + width * 4];
            let line = &src[self.offset * 4..][..width * 4];
            let mut draw = |left: usize, right: usize| {
                row[left * 4..right * 4].copy_from_slice(&line[left * 4..right * 4]);
                // Fixed vertical grid lines sit behind both curves.
                for &x in &self.columns {
                    if x >= left && x < right {
                        let p = &mut row[x * 4..x * 4 + 4];
                        if *p == bg {
                            p.copy_from_slice(&grid);
                        }
                    }
                }
            };
            // Only keep the pixels actually occupied by a menu or tooltip.
            let mut start = 0;
            for overlay in &self.covered {
                let y = y as i32;
                if y >= overlay.y && y < overlay.bottom() {
                    if start < overlay.x as usize {
                        draw(start, overlay.x as usize);
                    }
                    start = start.max(overlay.right() as usize);
                }
            }
            if start < width {
                draw(start, width);
            }
        }
    }
}

impl Motion {
    pub fn start(&mut self, end: Option<Instant>) {
        self.strips.clear();
        self.next = None;
        self.end = end;
    }
    pub fn delay(&self, now: Instant) -> f64 {
        self.end
            .map_or(0., |end| end.saturating_duration_since(now).as_secs_f64())
    }
    pub fn shift(&self, r: Rect) -> i32 {
        self.strips
            .last()
            .filter(|s| s.r.x == r.x && s.r.w == r.w && s.r.bottom() == r.bottom())
            .map_or(0, |s| (s.extra - s.offset) as i32)
    }
    pub fn protect(&mut self, r: Rect) {
        self.strips.retain_mut(|s| {
            let b = s.r;
            let x = b.x.max(r.x);
            let y = b.y.max(r.y);
            let w = b.right().min(r.right()) - x;
            let h = b.bottom().min(r.bottom()) - y;
            if w == b.w && h == b.h {
                return false;
            }
            if w > 0 && h > 0 {
                s.covered.push(rect(x - b.x, y - b.y, w, h));
                s.covered.sort_unstable_by_key(|r| r.x);
            }
            true
        });
        if self.strips.is_empty() {
            self.next = None
        }
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.next
    }
    fn schedule(&mut self, now: Instant, i: usize) {
        let s = &self.strips[i];
        let remaining = s.extra - s.offset;
        if let Some(end) = self.end
            && remaining > 0
        {
            let dt = Duration::from_secs_f64((remaining as f64 - 0.5) / s.pixels_per_sec);
            // Move a typical chart by 1–2 pixels per frame and coalesce
            // nearby updates. Slow sparklines still wake only per pixel.
            let period = Duration::from_secs_f64((2. / s.pixels_per_sec).clamp(0.075, 0.1));
            let next = (end - dt).max(now + period);
            self.next = Some(self.next.map_or(next, |old| old.min(next)));
        }
    }
    pub fn add(&mut self, mut strip: Strip, buffer: &mut [u8], stride: usize) {
        let now = Instant::now();
        if let Some(end) = self.end {
            strip.offset = strip.offset_at(end, now);
        }
        strip.synced = [strip.offset; 2];
        strip.copy(buffer, stride);
        if strip.offset < strip.extra {
            self.strips.push(strip);
            self.schedule(now, self.strips.len() - 1);
        }
    }
    pub fn scroll(
        &mut self,
        buffer: &mut [u8],
        width: u32,
        now: Instant,
        slot: usize,
    ) -> Vec<Rect> {
        let mut damage = vec![];
        self.next = None;
        let Some(end) = self.end else { return damage };
        for i in 0..self.strips.len() {
            let strip = &mut self.strips[i];
            let next = strip.offset_at(end, now);
            if next != strip.offset {
                damage.push(strip.r);
                strip.offset = next;
            }
            if next != strip.synced[slot] {
                strip.copy(buffer, width as usize * 4);
                strip.synced[slot] = next;
            }
            self.schedule(now, i);
        }
        damage
    }
}

impl Canvas<'_> {
    /// Paint the hover marker into the curve itself. It follows the real
    /// sample as the plot moves under the stationary tooltip.
    pub(super) fn marker(&mut self, area: Rect, x: i32, y: i32, color: Color) {
        let r = self.physical(area);
        let ring = self.t.surface;
        if let Some(s) = self
            .motion
            .strips
            .last_mut()
            .filter(|s| s.r.x == r.x && s.r.w == r.w && s.r.bottom() == r.bottom())
        {
            let x = (x as f32 * self.scale).round() as i32 - s.r.x + s.offset as i32;
            let y = (y as f32 * self.scale).round() as i32 - s.r.y;
            let mut layer = Canvas::new(
                &mut s.raster,
                s.r.w as u32 + s.extra as u32,
                s.r.h as u32,
                1.,
                self.fonts,
                self.t,
            );
            layer.dot(x, y, 5. * self.scale, ring);
            layer.dot(x, y, 3.8 * self.scale, color);
            let stride = self.pix.width() as usize * 4;
            s.copy(self.pix.data_mut(), stride);
        } else {
            self.dot(x, y, 5., ring);
            self.dot(x, y, 3.8, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scrolling_excludes_only_covered_pixels_in_both_buffers() {
        let mut m = Motion::default();
        let now = Instant::now();
        m.start(Some(now + Duration::from_secs(5)));
        let strip = Strip {
            r: rect(4, 3, 15, 7),
            raster: (0..20u8)
                .cycle()
                .take(20 * 7)
                .flat_map(|x| [x, 0, 0, 255])
                .collect(),
            extra: 5,
            pixels_per_sec: 1.,
            columns: vec![0, 7, 14],
            grid: 0x333333,
            background: 0x010101,
            offset: 0,
            synced: [0; 2],
            covered: vec![],
        };
        let mut pixels = vec![0; 24 * 14 * 4];
        m.add(strip, &mut pixels, 24 * 4);
        m.protect(rect(10, 5, 12, 2));
        m.protect(rect(8, 4, 4, 4));
        for y in 4..8 {
            for x in 8..12 {
                pixels[(y * 24 + x) * 4] = 255;
            }
        }
        let mut other = pixels.clone();
        let end = now + Duration::from_secs(5);
        assert_eq!(m.scroll(&mut pixels, 24, end, 0), vec![rect(4, 3, 15, 7)]);
        assert!(m.scroll(&mut other, 24, end, 1).is_empty());
        assert_eq!(pixels, other);
        assert_eq!(pixels[(5 * 24 + 9) * 4], 255);
        assert_eq!(pixels[(5 * 24 + 13) * 4], 9);
        assert_eq!(pixels[(5 * 24 + 5) * 4], 6);
        assert_eq!(pixels[(9 * 24 + 13) * 4], 14);
    }
}

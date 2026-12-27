use super::*;

struct Panel {
    bounds: Rect,
    inner: Rect,
    radius: i32,
    edge: Color,
    bg: Color,
}

impl Canvas<'_> {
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
        let panel = Panel {
            bounds,
            inner,
            radius,
            edge: edge | 0xff00_0000,
            bg: bg | 0xff00_0000,
        };
        for y in bounds.y..bounds.bottom() {
            let row = &mut pixels[(y as usize * stride + bounds.x as usize)..][..bounds.w as usize];
            panel.paint_row(row, y);
        }
    }
}

impl Panel {
    fn paint_row(&self, row: &mut [[u8; 4]], y: i32) {
        let Self {
            bounds,
            inner,
            radius,
            edge,
            bg,
        } = *self;
        let dy = (y - bounds.y).min(bounds.bottom() - 1 - y);
        if dy >= radius {
            let left = (inner.x - bounds.x).max(1) as usize;
            let right = (inner.right() - bounds.x).clamp(left as i32, bounds.w - 1) as usize;
            row[..left].fill(edge.to_le_bytes());
            row[left..right].fill(bg.to_le_bytes());
            row[right..].fill(edge.to_le_bytes());
            return;
        }
        let inside = y >= inner.y && y < inner.bottom() && dy > 0;
        row[radius as usize..(bounds.w - radius) as usize]
            .fill(if inside { bg } else { edge }.to_le_bytes());
        self.corners(row, dy, inside);
    }
    fn corners(&self, row: &mut [[u8; 4]], dy: i32, inside: bool) {
        let Self {
            bounds,
            inner,
            radius,
            edge,
            bg,
        } = *self;
        let outline = (inner.x - bounds.x).max(1).min(radius);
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

//! Small x-monotone plot rasterizer. Generate one coverage mask for a
//! whole series (including its joins) and composite the gradient once.
use super::{Color, mix};

type Pos = (f32, f32);

pub(super) struct Curve {
    width: usize,
    height: usize,
    mask: Vec<u8>,
    // First pixel inside the area below the curve in each column.
    fill: Vec<usize>,
}

impl Curve {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            mask: vec![0; width * height],
            fill: vec![height; width],
        }
    }

    fn segment(&mut self, (x, y): Pos, (end, bottom): Pos, radius: f32, area: bool) {
        let reach = radius + 0.5;
        let (dx, dy) = (end - x, bottom - y);
        let x0 = (x - reach) as usize;
        let x1 = ((end + reach).ceil() as usize).min(self.width);
        if x1 <= x0 {
            return;
        }
        let inv = (dx * dx + dy * dy).max(0.000001).recip();
        let k = dy / dx.max(0.00001);
        let span = reach * k.abs();
        let lo = y.min(bottom);
        let hi = y.max(bottom);
        for col in x0..x1 {
            let px = col as f32 + 0.5 - x;
            let center = y + px * k;
            if area && px >= 0. && px < dx {
                self.fill[col] = center.round() as usize;
            }
            // Restrict work to the few pixels touching this piece of stroke,
            // including the round end caps and very steep transitions.
            let a = ((center - span).max(lo).min(hi) - reach) as usize;
            let b = (((center + span).min(hi).max(lo) + reach).ceil() as usize).min(self.height);
            for row in a..b {
                let py = row as f32 + 0.5 - y;
                let t = ((px * dx + py * dy) * inv).clamp(0., 1.);
                let (u, v) = (px - dx * t, py - dy * t);
                let d2 = u * u + v * v;
                if d2 < reach * reach {
                    let a = (256. * (reach - d2.sqrt())) as u8;
                    let pixel = &mut self.mask[row * self.width + col];
                    *pixel = (*pixel).max(a);
                }
            }
        }
    }

    pub fn stroke(&mut self, points: &[Pos], width: f32, area: bool) {
        let Some(&first) = points.first() else { return };
        if points.len() == 1 {
            self.segment(first, first, width * 0.88, false);
            return;
        }
        for &[(x, y), (x1, y1)] in points.array_windows() {
            let (dx, dy) = (x1 - x, y1 - y);
            let radius = width / 2.;
            if dx < 0.25 || dy.abs() < 0.5 {
                self.segment((x, y), (x1, y1), radius, area);
                continue;
            }
            // Round the two ends of a straight ramp with tangent quadratics.
            // Each interval only depends on its own samples: a new extreme
            // cannot change the preceding slope after it has been displayed.
            let bend = (dx / 3.).min(6.);
            let rise = 0.5 * dy * bend / (dx - bend);
            let steps = ((2. * rise.abs()).sqrt().min(5. * bend).ceil() as usize).max(1);
            let mut last = (x, y);
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let next = (x + t * bend, y + t * t * rise);
                self.segment(last, next, radius, area);
                last = next;
            }
            for i in (0..=steps).rev() {
                let t = i as f32 / steps as f32;
                let next = (x1 - t * bend, y1 - t * t * rise);
                self.segment(last, next, radius, area);
                last = next;
            }
        }
    }

    pub fn composite(&mut self, raster: &mut [u8], color: Color, gradient: Option<(i32, u8)>) {
        let stroke = (color | 0xff00_0000).to_le_bytes();
        let rows = raster.as_chunks_mut::<4>().0.chunks_exact_mut(self.width);
        for (y, (row, alpha)) in rows.zip(self.mask.chunks_exact_mut(self.width)).enumerate() {
            if let Some((total, opacity)) = gradient {
                // Rows start as a solid background or a horizontal grid rule.
                let amount =
                    (3. + (opacity - 3) as f32 * (self.height - y) as f32 / total as f32) / 255.;
                let shade =
                    (mix(u32::from_le_bytes(row[0]), color, amount) | 0xff00_0000).to_le_bytes();
                for (p, &top) in row.iter_mut().zip(&self.fill) {
                    if y >= top {
                        *p = shade;
                    }
                }
            }
            for (p, a) in row.iter_mut().zip(alpha) {
                if *a == 0 {
                    continue;
                }
                *p = if *a == 255 {
                    stroke
                } else {
                    (mix(u32::from_le_bytes(*p), color, *a as f32 / 255.) | 0xff00_0000)
                        .to_le_bytes()
                };
                *a = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_peaks_and_subpixel_samples_leave_no_holes() {
        let mut line = Curve::new(360, 140);
        // Uneven samples, a narrow peak, a plateau and one almost vertical edge.
        line.stroke(
            &[
                (-5., 134.),
                (40., 12.),
                (40.28, 132.),
                (65., 132.),
                (175., 70.),
                (254., 2.),
                (255., 136.),
                (409., 54.),
            ],
            1.65,
            true,
        );
        for col in 0..line.width {
            assert!(
                line.mask.chunks_exact(line.width).any(|r| r[col] >= 100),
                "missing horizontal sample at {col}"
            );
            assert!(line.fill[col] < 139);
        }
        for y in 13..132 {
            let r = &line.mask[y * line.width..][..line.width];
            assert!(
                r[39..42].iter().any(|a| *a >= 120),
                "missing vertical sample at {y}"
            );
        }
    }

    #[test]
    fn two_overlapping_series_keep_both_colors_and_real_breaks() {
        let mut c = Curve::new(128, 40);
        let mut pixels = vec![0; 128 * 40 * 4];
        for (color, width, area) in [(0xff0000, 3.2, true), (0x0000ff, 1.65, false)] {
            c.stroke(&[(0., 22.), (30., 22.), (55., 22.)], width, area);
            c.stroke(&[(82., 22.), (128., 22.)], width, area);
            c.composite(&mut pixels, color, area.then_some((40, 92)));
        }
        for x in (2..54).chain(83..126) {
            let blue = pixels[(21 * 128 + x) * 4];
            let red = pixels[(20 * 128 + x) * 4 + 2];
            assert!(red > 100 && blue > 150);
        }
        for y in 0..40 {
            assert_eq!(pixels[(y * 128 + 65) * 4..][..3], [0, 0, 0]);
        }
    }
}

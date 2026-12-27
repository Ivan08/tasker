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
    touched: Vec<u32>,
}

impl Curve {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            mask: vec![0; width * height],
            fill: vec![height; width],
            touched: Vec::with_capacity(width * 3),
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
                    let i = row * self.width + col;
                    let pixel = &mut self.mask[i];
                    if *pixel == 0 && a > 0 {
                        self.touched.push(i as u32);
                    }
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
        let pixels = raster.as_chunks_mut::<4>().0;
        if let Some((total, opacity)) = gradient {
            self.shade(pixels, color, total, opacity);
        }
        // A stroke occupies only a few rows per column. Clear the same
        // coverage entries we composite and reuse the mask for series two.
        for i in self.touched.drain(..) {
            let at = i as usize;
            let p = &mut pixels[at];
            let a = std::mem::take(&mut self.mask[at]);
            *p = if a == 255 {
                stroke
            } else {
                (mix(u32::from_le_bytes(*p), color, a as f32 / 255.) | 0xff00_0000).to_le_bytes()
            };
        }
    }

    fn shade(&self, pixels: &mut [[u8; 4]], color: Color, total: i32, opacity: u8) {
        let rows = pixels.chunks_exact_mut(self.width);
        let mut shades = Vec::with_capacity(self.height);
        for (y, row) in rows.enumerate() {
            let amount =
                (3. + (opacity - 3) as f32 * (self.height - y) as f32 / total as f32) / 255.;
            shades
                .push((mix(u32::from_le_bytes(row[0]), color, amount) | 0xff00_0000).to_le_bytes());
        }
        // Draw in narrow bands to keep writes to nearby rows in cache.
        for (i, tops) in self.fill.chunks(16).enumerate() {
            let x = i * 16;
            let first = *tops.iter().min().unwrap();
            let solid = *tops.iter().max().unwrap();
            for (y, &shade) in shades.iter().enumerate().take(solid).skip(first) {
                let left = y * self.width + x;
                for (pixel, &top) in pixels[left..left + tops.len()].iter_mut().zip(tops) {
                    if y >= top {
                        *pixel = shade;
                    }
                }
            }
            for (y, &shade) in shades.iter().enumerate().skip(solid) {
                let left = y * self.width + x;
                pixels[left..left + tops.len()].fill(shade);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_composite(line: &Curve, pixels: &mut [u32], color: Color, gradient: Option<u8>) {
        for (i, p) in pixels.iter_mut().enumerate() {
            let (x, y) = (i % line.width, i / line.width);
            if let Some(opacity) = gradient
                && y >= line.fill[x]
            {
                let strength = (opacity - 3) as f32 * (line.height - y) as f32 / 80.;
                *p = mix(*p, color, (3. + strength) / 255.) | 0xff00_0000;
            }
            let coverage = line.mask[i];
            if coverage > 0 {
                *p = mix(*p, color, coverage as f32 / 255.) | 0xff00_0000;
            }
        }
    }

    #[test]
    fn sparse_strokes_and_gradient_bands_match_full_compositing() {
        for w in [7, 16, 17, 91, 128, 293] {
            let mut curve = Curve::new(w, 60);
            let mut expected = vec![0xff171c24_u32; 60 * w];
            expected[22 * w..23 * w].fill(0xff232c38);
            let mut pixels: Vec<_> = expected.iter().map(|p| p.to_le_bytes()).collect();
            for (color, opacity) in [(0xff2e86, Some(92)), (0x4ea2ff, None)] {
                let end = w as f32;
                let points = [(-3., 57.), (4., 1.), (4.4, 51.), (end, 23.)];
                curve.stroke(&points, 2.45, opacity.is_some());
                curve.stroke(&[(2., 32.), (end, 21.)], 1.65, false);
                full_composite(&curve, &mut expected, color, opacity);
                curve.composite(pixels.as_flattened_mut(), color, opacity.map(|a| (80, a)));
                assert!(curve.mask.iter().all(|&a| a == 0) && curve.touched.is_empty());
                for (i, (&px, &want)) in pixels.iter().zip(&expected).enumerate() {
                    assert_eq!(u32::from_le_bytes(px), want, "width {w} pixel {i}");
                }
            }
        }
    }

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

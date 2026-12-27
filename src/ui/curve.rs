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
        let mut start = slope(points, 0);
        for i in 1..points.len() {
            let (x, y) = points[i - 1];
            let (x1, y1) = points[i];
            let end = slope(points, i);
            // Hermite interpolation with linear time. Bound chord error by
            // curvature; short, steep sections need only sub-pixel x steps.
            let dx = x1 - x;
            let c = dx * start;
            let a = 2. * (y - y1) + c + dx * end;
            let b = y1 - y - c - a;
            let curvature = b.abs().max((3. * a + b).abs());
            let n = ((curvature * 2.).sqrt().min(dx * 5.).ceil() as usize).clamp(1, 256);
            let mut last = (x, y);
            for j in 1..n {
                let t = j as f32 / n as f32;
                let next = (x + t * dx, y + t * (c + t * (b + t * a)));
                self.segment(last, next, width / 2., area);
                last = next;
            }
            self.segment(last, (x1, y1), width / 2., area);
            start = end;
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

// Shape-preserving Hermite tangents. Use one tangent at each sample,
// flattening real extrema only, with no overshoot or artificial steps.
fn slope(points: &[(f32, f32)], i: usize) -> f32 {
    let gradient = |a: usize, b: usize| {
        let dx = points[b].0 - points[a].0;
        if dx <= 0.001 {
            0.
        } else {
            (points[b].1 - points[a].1) / dx
        }
    };
    if i == 0 {
        return gradient(0, 1);
    }
    if i + 1 == points.len() {
        return gradient(i - 1, i);
    }
    let (a, b) = (gradient(i - 1, i), gradient(i, i + 1));
    if a * b <= 0. {
        0.
    } else {
        2. * a * b / (a + b)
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

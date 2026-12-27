use super::{Canvas, Color, Icon, Rect, shapes::SHAPES};
use tiny_skia::PathBuilder;

struct IconGrid {
    x: f32,
    y: f32,
    k: f32,
}

impl IconGrid {
    fn path(&self, icon: Icon) -> PathBuilder {
        let Self { x, y, k } = *self;
        let mut b = PathBuilder::new();
        for line in SHAPES[icon as usize].paths {
            let (a, v) = line[0];
            b.move_to(x + k * a, y + k * v);
            for &(a, v) in &line[1..] {
                b.line_to(x + k * a, y + k * v);
            }
        }
        self.details(icon, &mut b);
        b
    }

    fn details(&self, icon: Icon, b: &mut PathBuilder) {
        let Self { x, y, k } = *self;
        match icon {
            Icon::Sun | Icon::Gear => {
                for i in 0..8 {
                    let (sn, cs) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
                    b.move_to(x + (12. + sn * 7.) * k, y + (12. + cs * 7.) * k);
                    b.line_to(x + (12. + sn * 10.) * k, y + (12. + cs * 10.) * k);
                }
            }
            Icon::Moon => self.moon(b),
            Icon::User | Icon::Users => {
                b.move_to(x + 3. * k, y + 20. * k);
                b.cubic_to(
                    x + 3. * k,
                    y + 12. * k,
                    x + 17. * k,
                    y + 12. * k,
                    x + 17. * k,
                    y + 20. * k,
                );
            }
            Icon::Cpu => {
                for a in [8., 12., 16.] {
                    for (p, q) in [(2., 5.), (19., 22.)] {
                        b.move_to(x + a * k, y + p * k);
                        b.line_to(x + a * k, y + q * k);
                        b.move_to(x + p * k, y + a * k);
                        b.line_to(x + q * k, y + a * k);
                    }
                }
            }
            Icon::Globe => self.globe(b),
            _ => {}
        }
    }

    fn moon(&self, b: &mut PathBuilder) {
        let Self { x, y, k } = *self;
        b.move_to(x + k * 20., y + k * 14.);
        b.cubic_to(
            x + k * 17.,
            y + k * 24.,
            x - k * 2.,
            y + k * 20.,
            x + k * 5.,
            y + k * 7.,
        );
        b.line_to(x + k * 10., y + k * 3.);
        b.cubic_to(
            x + k * 8.,
            y + k * 11.,
            x + k * 13.,
            y + k * 16.,
            x + k * 20.,
            y + k * 14.,
        );
    }

    fn globe(&self, b: &mut PathBuilder) {
        let Self { x, y, k } = *self;
        b.move_to(x + 12. * k, y + 2.5 * k);
        b.cubic_to(
            x + 5.5 * k,
            y + 6. * k,
            x + 5.5 * k,
            y + 18. * k,
            x + 12. * k,
            y + 21.5 * k,
        );
        b.cubic_to(
            x + 18.5 * k,
            y + 18. * k,
            x + 18.5 * k,
            y + 6. * k,
            x + 12. * k,
            y + 2.5 * k,
        );
    }
}
impl Canvas<'_> {
    pub(super) fn vector_icon(&mut self, icon: Icon, r: Rect, c: Color) {
        use Icon::*;
        let k = r.w.min(r.h) as f32 / 24.;
        if k <= 0. {
            return;
        }
        let x = r.cx() as f32 - 12. * k;
        let y = r.mid() as f32 - 12. * k;

        let grid = IconGrid { x, y, k };
        match icon {
            Mark => self.mark(r, &grid),
            More => {
                for v in [5, 12, 19] {
                    self.dot((x + k * v as f32).round() as i32, r.mid(), 1.7 * k, c);
                }
            }
            _ => self.outline(icon, &grid, c),
        }
    }

    fn mark(&mut self, r: Rect, grid: &IconGrid) {
        let IconGrid { x, y, k } = *grid;
        self.round(r, r.w / 4, 0x307bec);
        let mut p = PathBuilder::new();
        p.move_to(x + 4. * k, y + 12.5 * k);
        for (a, v) in [(7.5, 12.5), (10., 6.), (14., 18.), (16.5, 11.), (20., 11.)] {
            p.line_to(x + a * k, y + v * k);
        }
        self.stroke(&p.finish().unwrap(), 0xffffff, 2.1 * k);
    }
    fn outline(&mut self, icon: Icon, grid: &IconGrid, c: Color) {
        let IconGrid { x, y, k } = *grid;
        for &(xx, yy, rr) in SHAPES[icon as usize].circles {
            if let Some(p) = PathBuilder::from_circle(x + xx * k, y + yy * k, rr * k) {
                self.stroke(&p, c, (1.8 * k).max(1.));
            }
        }
        let b = grid.path(icon);
        if let Some(path) = b.finish() {
            if icon == Icon::Play {
                self.fill_path(&path, c, 255);
            } else {
                let weight = if icon == Icon::Pause { 3. } else { 1.8 };
                self.stroke(&path, c, (k * weight).max(1.2));
            }
        }
    }
}

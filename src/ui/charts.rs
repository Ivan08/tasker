use super::curve::Curve;
use super::motion::Strip;
use super::*;
use std::collections::VecDeque;

mod grid;
mod summary;
use grid::Grid;
pub(super) fn top(line: Option<&VecDeque<Point>>) -> f64 {
    line.into_iter()
        .flatten()
        .map(|p| p.value)
        .fold(0., f64::max)
}
pub(super) fn ceiling(n: f64) -> f64 {
    let n = n.max(1.);
    let base = 10f64.powf(n.log10().floor());
    let step = n / base;
    base * if step <= 1. {
        1.
    } else if step <= 2. {
        2.
    } else if step <= 5. {
        5.
    } else {
        10.
    }
}
// A fixed window avoids jumps in scale at 10 and 30 seconds.
pub(super) const SECONDS: f64 = WINDOW.as_secs() as f64;
type Line<'a> = Option<&'a VecDeque<Point>>;

#[derive(Clone, Copy)]
pub(super) struct Plot {
    pub r: Rect,
    pub now: Instant,
    pub seconds: f64,
    pub max: f64,
}
impl Plot {
    pub fn new(r: Rect, now: Instant, max: f64) -> Self {
        Self {
            r,
            now,
            max,
            seconds: SECONDS,
        }
    }
    pub fn spark(self, c: &mut Canvas, line: Line<'_>, color: Color) {
        self.draw(c, (line, color), (None, 0), (0, 0));
    }
    fn pos(self, p: &Point) -> (f32, f32) {
        let age = self.now.saturating_duration_since(p.at).as_secs_f64();
        let x = self.r.right() as f64 - age / self.seconds * self.r.w as f64;
        let y = (self.r.bottom() - 2) as f64
            - (self.r.h - 4) as f64 * (p.value / self.max.max(1.)).clamp(0., 1.);
        (x as f32, y as f32)
    }
    pub fn nearest(self, c: &Canvas, line: Line<'_>, x: i32) -> Option<(Point, i32, i32)> {
        let shift = c.motion.shift(c.physical(self.r)) / c.scale;
        line?
            .iter()
            .filter_map(|p| {
                let (xx, yy) = self.pos(p);
                let col = xx + shift;
                (col >= self.r.x as f32 && col <= self.r.right() as f32).then_some((
                    *p,
                    (col.round() as i32).min(self.r.right() - 1),
                    yy.round() as i32,
                ))
            })
            .min_by_key(|(_, col, _)| (col - x).abs())
    }
    pub fn draw(
        self,
        c: &mut Canvas,
        first: (Line<'_>, Color),
        second: (Line<'_>, Color),
        grid: (i32, i32),
    ) {
        let r = c.physical(self.r);
        if r.w < 3 || r.h < 4 {
            return;
        }

        let grid = Grid::new(c, r, grid);
        let peak = top(first.0).max(top(second.0));
        let span = self.span(first.0, second.0);
        let (raster, travel) = self.raster(c, r, peak, span);
        let skip = r.h - raster.h;
        grid.draw_above(c, r, skip);
        grid.prepare(&mut c.plot_raster, raster.w, raster.h, skip);
        raster.paint(c, first, second);
        let strip = Strip::new(
            r.with_y(r.y + skip, raster.h),
            travel,
            grid.cols,
            c.t.rule,
            grid.background,
        );
        let stride = c.pix.width() as usize * 4;
        c.motion
            .add(strip, &c.plot_raster, c.pix.data_mut(), stride);
    }

    fn raster(self, c: &Canvas, r: Rect, peak: f64, span: Duration) -> (Raster, motion::Travel) {
        let pad = (2.0 * c.scale).max(1.).min((r.h.min(r.w) as f32 - 1.) / 2.);
        let height = (r.h as f32 - 2. * pad).max(1.);
        // The time axis covers the entire width. An x inset would expose
        // the background just before every new sample, especially on HiDPI.
        let speed = r.w as f64 / self.seconds;
        let occupied = (height as f64 * (peak / self.max.max(1.)).clamp(0., 1.)) as i32;
        // Don't copy empty plot rows above the peak on every animation frame.
        let skip = (r.h - occupied - (2. * pad).ceil() as i32 - 3).max(0);
        let travel = c.motion.travel(speed, span);
        let tip = r.w as f32 + travel.tip();
        let w = r.w as usize + travel.extra();
        let h = r.h - skip;

        let raster = Raster {
            plot: self,
            r,
            w,
            h,
            tip,
            pad,
            height,
            speed,
        };
        (raster, travel)
    }
    fn span(self, first: Line<'_>, second: Line<'_>) -> Duration {
        // At startup, after a long pause or for a newly selected PID, only
        // animate the available, contiguous part of the newest interval.
        [first, second]
            .into_iter()
            .flatten()
            .filter_map(|s| {
                s.iter()
                    .rev()
                    .find(|p| p.break_before)
                    .or_else(|| s.front())
            })
            .map(|p| self.now.saturating_duration_since(p.at))
            .max()
            .unwrap_or_default()
    }
}

/// Physical dimensions of the moving part of a plot. Everything above it is static.
struct Raster {
    plot: Plot,
    r: Rect,
    w: usize,
    h: i32,
    tip: f32,
    pad: f32,
    height: f32,
    speed: f64,
}

impl Raster {
    fn paint(&self, c: &mut Canvas, first: (Line<'_>, Color), second: (Line<'_>, Color)) {
        let mut curve = Curve::new(self.w, self.h as usize);
        let thick = if self.plot.r.h > 80 { 2.05 } else { 1.65 };
        let double = second.0.is_some_and(|l| !l.is_empty());
        for (samples, col, primary) in [(first.0, first.1, true), (second.0, second.1, false)] {
            let Some(samples) = samples else { continue };
            let thickness = (c.scale
                * if primary && double {
                    // Keep a visible rim of the first series on coincident values.
                    thick + 1.15
                } else if primary {
                    thick
                } else {
                    thick - 0.18
                })
            .max(1.);

            self.stroke(&mut curve, samples, thickness, primary);
            curve.composite(
                &mut c.plot_raster,
                col,
                primary.then_some((self.r.h, if c.t.light { 65 } else { 92 })),
            );
        }
    }
    fn stroke(&self, curve: &mut Curve, samples: &VecDeque<Point>, thickness: f32, primary: bool) {
        let Self {
            plot,
            w,
            h,
            tip,
            pad,
            height,
            speed,
            ..
        } = *self;
        let mut points = Vec::with_capacity(samples.len());
        for p in samples {
            if p.break_before && !points.is_empty() {
                curve.stroke(&points, thickness, primary);
                points.clear();
            }
            let age = plot.now.saturating_duration_since(p.at).as_secs_f64();
            let x = tip - (age * speed) as f32;
            let y = h as f32 - pad - height * (p.value / plot.max.max(1.)).clamp(0., 1.) as f32;
            points.push((x, y));
        }
        curve.stroke(&points, thickness, primary);
        // The final fractional pixel also needs a neighbour for blending.
        // Extend only the live endpoint, never a missing measurement.
        if tip < w as f32
            && samples.back().is_some_and(|p| p.at == plot.now)
            && let Some(&last) = points.last()
        {
            curve.stroke(&[last, (w as f32, last.1)], thickness, primary);
        }
    }
}

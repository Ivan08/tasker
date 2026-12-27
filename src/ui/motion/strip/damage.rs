use super::{Rect, rect};

// One tall, narrow peak should not force either display server to copy
// the entire empty band above a much lower baseline on every frame.
pub(super) struct Bands {
    plot: Rect,
    first: usize,
    last: usize,
    regions: [Option<Rect>; 2],
}

impl Bands {
    pub fn new(plot: Rect, first: usize, last: usize) -> Self {
        Self {
            plot,
            first,
            last,
            regions: [None; 2],
        }
    }

    pub fn row(&mut self, y: i32, start: usize, end: usize) {
        let left = start.saturating_sub(self.last);
        let right = end.saturating_sub(self.first).min(self.plot.w as usize);
        if left < right {
            let r = rect(
                self.plot.x + left as i32,
                self.plot.y + y,
                (right - left) as i32,
                1,
            );
            let band = &mut self.regions[usize::from(y >= self.plot.h / 2)];
            *band = Some(band.map_or(r, |old| join(old, r)));
        }
    }

    pub fn finish(self) -> [Option<Rect>; 2] {
        let [Some(a), Some(b)] = self.regions else {
            return [self.regions[0].or(self.regions[1]), None];
        };
        let single = join(a, b);
        let pixels = single.w * single.h;
        let saved = pixels - a.w * a.h - b.w * b.h;
        // A second protocol request is only worthwhile for a large
        // reduction in the number of pixels transferred.
        if saved >= 32768 && saved >= pixels / 4 {
            self.regions
        } else {
            [Some(single), None]
        }
    }
}

fn join(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    rect(x, a.y, a.right().max(b.right()) - x, b.bottom() - a.y)
}

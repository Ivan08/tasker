use super::*;

type Pixel = [u8; 4];

mod edges;
use edges::{Edges, Scan};

pub(in crate::ui) struct Strip {
    pub(super) r: Rect,
    pub(super) travel: Travel,
    pub(super) offset: usize,
    pub(super) synced: [usize; 2],
    pub(super) damage: Rect,
    edges: Edges,
    columns: Vec<usize>,
    rules: Vec<bool>,
    grid: Pixel,
    background: Pixel,
    covered: Vec<Rect>,
}

impl Strip {
    pub fn new(
        r: Rect,
        travel: Travel,
        columns: Vec<usize>,
        grid: Color,
        background: Color,
    ) -> Self {
        let mut rules = vec![false; r.w as usize];
        for &x in &columns {
            rules[x] = true;
        }
        Self {
            r,
            travel,
            offset: 0,
            synced: [0; 2],
            damage: r,
            edges: Edges::default(),
            columns,
            rules,
            grid: (grid | 0xff00_0000).to_le_bytes(),
            background: (background | 0xff00_0000).to_le_bytes(),
            covered: Vec::new(),
        }
    }

    pub(super) fn matches(&self, r: Rect) -> bool {
        self.r.x == r.x && self.r.w == r.w && self.r.bottom() == r.bottom()
    }

    pub(super) fn reuse(&mut self, old: Self) {
        self.edges = old.edges;
    }

    pub(super) fn protect(&mut self, r: Rect) -> bool {
        let b = self.r;
        let x = b.x.max(r.x);
        let y = b.y.max(r.y);
        let w = b.right().min(r.right()) - x;
        let h = b.bottom().min(r.bottom()) - y;
        if w == b.w && h == b.h {
            return false;
        }
        if w > 0 && h > 0 {
            let area = rect(x - b.x, y - b.y, w, h);
            self.covered.push(area);
            self.edges.protect(area, self.travel.end / UNIT);
        }
        true
    }

    fn width(&self) -> usize {
        self.r.w as usize + self.travel.extra()
    }

    fn prepare(&mut self, raster: &[u8], stride: usize) -> bool {
        let pitch = self.width();
        let shift = self.travel.end / UNIT;
        let mut grid = vec![false; pitch];
        for &x in &self.columns {
            grid[x..=x + shift].fill(true);
        }
        let scan = Scan {
            width: self.r.w as usize,
            shift,
            grid: &grid,
            background: self.background,
        };
        self.edges.reset(stride);
        let (mut left, mut right) = (pitch, 0);
        let (mut top, mut bottom) = (self.r.h, 0);
        for (y, row) in raster.as_chunks::<4>().0.chunks_exact(pitch).enumerate() {
            if let Some((start, end)) = self.edges.scan(row, y, &scan) {
                left = left.min(start);
                right = right.max(end);
                top = top.min(y as i32);
                bottom = y as i32 + 1;
            }
        }
        let left = left.saturating_sub(shift);
        let right = right.saturating_sub(self.offset / UNIT).min(scan.width);
        if left >= right {
            return false;
        }
        self.damage = rect(
            self.r.x + left as i32,
            self.r.y + top,
            (right - left) as i32,
            bottom - top,
        );
        true
    }

    pub(super) fn paint(&mut self, raster: &[u8], buffer: &mut [u8], stride: usize) -> bool {
        let out = buffer.as_chunks_mut::<4>().0;
        let width = self.r.w as usize;
        let pixels = raster.as_chunks::<4>().0;
        for (y, row) in pixels.chunks_exact(self.width()).enumerate() {
            let base = (self.r.y as usize + y) * (stride / 4) + self.r.x as usize;
            let source = &row[self.offset / UNIT..];
            let line = &mut out[base..base + width];
            line.copy_from_slice(&source[..width]);
            for &x in &self.columns {
                if line[x] == self.background {
                    line[x] = self.grid;
                }
            }
        }
        if self.travel.span.is_zero() || !self.prepare(raster, stride / 4) {
            return false;
        }
        if !self.offset.is_multiple_of(UNIT) {
            self.update(buffer, stride, self.offset);
        }
        true
    }

    fn over_grid(&self, x: usize, p: Pixel) -> Pixel {
        if self.rules[x] && p == self.background {
            self.grid
        } else {
            p
        }
    }

    pub(super) fn advance(&mut self, remaining: Duration) -> bool {
        let next = self.travel.offset(remaining).max(self.offset);
        let moved = next != self.offset;
        self.offset = next;
        moved
    }

    // Wayland may alternate two buffers or reuse the same one.
    pub(super) fn sync(&mut self, buffer: &mut [u8], stride: usize, slot: usize) {
        if self.offset != self.synced[slot] {
            self.update(buffer, stride, self.synced[slot]);
            self.synced[slot] = self.offset;
        }
    }

    fn update(&self, buffer: &mut [u8], stride: usize, previous: usize) {
        let stride = stride / 4;
        let out =
            &mut buffer.as_chunks_mut::<4>().0[self.r.y as usize * stride + self.r.x as usize..];
        let shift = self.offset / UNIT;
        let moved = shift - previous / UNIT;
        let fraction = (self.offset % UNIT) as u64;
        self.edges.draw(out, shift, fraction);
        self.draw_clipped(out, stride, shift, fraction);
        if moved != 0 {
            self.restore(out, stride, shift, moved);
        }
    }

    fn visible(&self, x: usize, y: usize) -> bool {
        !self
            .covered
            .iter()
            .any(|r| r.contains((x as i32, y as i32)))
    }

    fn draw_clipped(&self, out: &mut [Pixel], stride: usize, shift: usize, fraction: u64) {
        for edge in &self.edges.clipped {
            let y = edge.y as usize;
            let col = (edge.x as usize).wrapping_sub(shift);
            if col < self.r.w as usize && self.visible(col, y) {
                let left = self.over_grid(col, edge.left);
                let right = self.over_grid(col, edge.right);
                out[y * stride + col] = edges::blend(left, right, fraction);
            }
        }
    }

    fn restore(&self, out: &mut [Pixel], stride: usize, shift: usize, moved: usize) {
        for gap in &self.edges.gaps {
            let (x, y) = (gap.x as usize, gap.y as usize);
            let start = x.saturating_sub(shift);
            let end = (x + moved.min(gap.len as usize))
                .saturating_sub(shift)
                .min(self.r.w as usize);
            for i in start..end {
                if self.visible(i, y) {
                    out[y * stride + i] = self.over_grid(i, gap.color);
                }
            }
        }
    }
}

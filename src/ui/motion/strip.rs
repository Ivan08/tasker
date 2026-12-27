use super::*;

type Pixel = [u8; 4];

// Source pixels whose right neighbour differs. Within a uniform stretch
// of background, grid or gradient, horizontal movement changes nothing.
struct Edge {
    x: u32,
    y: u32,
    left: Pixel,
    right: Pixel,
}

pub(in crate::ui) struct Strip {
    pub(super) r: Rect,
    pub(super) travel: Travel,
    pub(super) offset: usize,
    pub(super) synced: [usize; 2],
    pub(super) damage: Rect,
    edges: Vec<Edge>,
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
            edges: Vec::new(),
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
            self.covered.push(rect(x - b.x, y - b.y, w, h));
        }
        true
    }

    fn width(&self) -> usize {
        self.r.w as usize + self.travel.extra()
    }

    fn prepare(&mut self, raster: &[u8]) -> bool {
        let pitch = self.width();
        let pixels = raster.as_chunks::<4>().0;
        self.edges.clear();
        let (mut left, mut right) = (pitch, 0);
        for (y, row) in pixels.chunks_exact(pitch).enumerate() {
            for (x, pair) in row.windows(2).enumerate() {
                if pair[0] != pair[1] {
                    self.edges.push(Edge {
                        x: x as u32,
                        y: y as u32,
                        left: pair[0],
                        right: pair[1],
                    });
                    left = left.min(x);
                    right = right.max(x + 1);
                }
            }
        }
        let Some(first) = self.edges.first() else {
            return false;
        };
        let left = left.saturating_sub(self.travel.end / UNIT);
        let right = right
            .saturating_sub(self.offset / UNIT)
            .min(self.r.w as usize);
        if left >= right {
            return false;
        }
        self.damage = rect(
            self.r.x + left as i32,
            self.r.y + first.y as i32,
            (right - left) as i32,
            (self.edges.last().unwrap().y + 1 - first.y) as i32,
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
        if self.travel.span.is_zero() || !self.prepare(raster) {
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
        let width = self.r.w as usize;
        let shift = self.offset / UNIT;
        let old = previous / UNIT;
        let frac = (self.offset % UNIT) as u16;
        for edge in &self.edges {
            let (x, y) = (edge.x as usize, edge.y as usize);
            let col = x.wrapping_sub(shift);
            let visible = |col| {
                !self
                    .covered
                    .iter()
                    .any(|r| r.contains((col as i32, y as i32)))
            };
            if col < width && visible(col) {
                let a = self.over_grid(col, edge.left);
                let b = self.over_grid(col, edge.right);
                out[y * stride + col] = blend(a, b, frac);
            }
            // As an edge crosses a whole pixel, restore the region it left.
            // Edges are sorted left to right, so the next transition wins
            // when a slow compositor skips several frames.
            if old != shift {
                let start = (x + 1).saturating_sub(shift);
                let end = (x + 1).saturating_sub(old).min(width);
                for i in start..end {
                    if visible(i) {
                        out[y * stride + i] = self.over_grid(i, edge.right);
                    }
                }
            }
        }
    }
}

fn blend(a: Pixel, b: Pixel, fraction: u16) -> Pixel {
    // Interpolate the red and blue lanes in parallel. Raster pixels are
    // opaque XRGB and each widened channel fits in 16 bits including rounding.
    let a = u32::from_le_bytes(a);
    let b = u32::from_le_bytes(b);
    let f = u32::from(fraction);
    let rb = ((a & 0x00ff00ff) * (256 - f) + (b & 0x00ff00ff) * f + 0x00800080) >> 8;
    let g = ((a & 0x0000ff00) * (256 - f) + (b & 0x0000ff00) * f + 0x00008000) >> 8;
    (0xff000000 | (rb & 0x00ff00ff) | (g & 0x0000ff00)).to_le_bytes()
}

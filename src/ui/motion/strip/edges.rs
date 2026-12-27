use super::{Pixel, Rect};

// Most transitions stay inside the plot and never touch a vertical grid
// line. Store their framebuffer position and colour slope once per sample.
struct Blend {
    index: usize,
    base: u64,
    slope: u64,
}

fn lanes(rgb: u32) -> u64 {
    let c = u64::from(rgb);
    (c | c << 24) & 0x00ff_00ff_00ff
}

impl Blend {
    fn new(index: usize, left: Pixel, right: Pixel) -> Self {
        let left = lanes(u32::from_le_bytes(left));
        let slope = lanes(u32::from_le_bytes(right)).wrapping_sub(left);
        Self {
            index,
            base: (left << 8) | 0x0080_0080_0080,
            slope,
        }
    }

    fn color(&self, fraction: u64) -> Pixel {
        // Three independent 16-bit lanes. Even a decreasing channel ends
        // in [0, 255 * 256 + 128], so no carry can reach an adjacent lane.
        let v = self.base.wrapping_add(self.slope.wrapping_mul(fraction));
        let rb = (v >> 8) as u32 & 0xff00ff;
        let g = (v >> 32) as u32 & 0xff00;
        (0xff00_0000 | rb | g).to_le_bytes()
    }
}

// Transitions that can cross a plot boundary or a vertical grid line.
pub(super) struct Edge {
    pub x: u32,
    pub y: u32,
    pub left: Pixel,
    pub right: Pixel,
}

// The uniform stretch after a run of transitions. When a whole pixel
// moves, only the end of each run needs restoring, even for skipped frames.
pub(super) struct Gap {
    pub x: u32,
    pub y: u32,
    pub len: u32,
    pub color: Pixel,
}

#[derive(Default)]
pub(super) struct Edges {
    fixed: Vec<Blend>,
    pub clipped: Vec<Edge>,
    pub gaps: Vec<Gap>,
}

pub(super) struct Scan<'a> {
    pub stride: usize,
    pub width: usize,
    pub shift: usize,
    pub grid: &'a [bool],
    pub background: Pixel,
}

impl Edges {
    pub fn clear(&mut self) {
        self.fixed.clear();
        self.clipped.clear();
        self.gaps.clear();
    }

    pub fn scan(&mut self, row: &[Pixel], y: usize, scan: &Scan<'_>) -> Option<(usize, usize)> {
        let mut start = row.len();
        let mut end = row.len();
        transitions(row, |x| {
            if end < x {
                self.gap(end, x, y, row[x]);
            }
            start = start.min(x);
            end = x + 1;
            self.transition((x, y), [row[x], row[x + 1]], scan);
        });
        if end == row.len() {
            return None;
        }
        self.gap(end, row.len(), y, row[end]);
        Some((start, end))
    }

    fn transition(&mut self, (x, y): (usize, usize), [left, right]: [Pixel; 2], scan: &Scan<'_>) {
        let grid = scan.grid[x] && (left == scan.background || right == scan.background);
        if x < scan.shift || x >= scan.width || grid {
            self.clipped.push(Edge {
                x: x as u32,
                y: y as u32,
                left,
                right,
            });
        } else {
            self.fixed
                .push(Blend::new(y * scan.stride + x, left, right));
        }
    }
    fn gap(&mut self, start: usize, end: usize, y: usize, color: Pixel) {
        self.gaps.push(Gap {
            x: start as u32,
            y: y as u32,
            len: (end - start) as u32,
            color,
        });
    }

    pub fn draw(&self, out: &mut [Pixel], shift: usize, fraction: u64, clip: (&[Rect], usize)) {
        let (covered, stride) = clip;
        if covered.is_empty() {
            for edge in &self.fixed {
                out[edge.index - shift] = edge.color(fraction);
            }
            return;
        }
        for edge in &self.fixed {
            let at = edge.index - shift;
            let point = ((at % stride) as i32, (at / stride) as i32);
            if !covered.iter().any(|r| r.contains(point)) {
                out[at] = edge.color(fraction);
            }
        }
    }
}

pub(super) fn blend(left: Pixel, right: Pixel, fraction: u64) -> Pixel {
    Blend::new(0, left, right).color(fraction)
}

// Skip long uniform stretches with a single block comparison. Do not
// include the last pixel: it has no neighbour in this row.
fn transitions(row: &[Pixel], mut hit: impl FnMut(usize)) {
    let end = row.len() - 1;
    for x in (0..end).step_by(8) {
        if x + 8 <= end && row[x..x + 8] == row[x + 1..x + 9] {
            continue;
        }
        for i in x..(x + 8).min(end) {
            if row[i] != row[i + 1] {
                hit(i);
            }
        }
    }
}

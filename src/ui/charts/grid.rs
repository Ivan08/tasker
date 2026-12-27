use super::*;

pub(super) struct Grid {
    pub cols: Vec<usize>,
    rows: Vec<i32>,
    pub background: Color,
    line: [u8; 4],
}

impl Grid {
    pub fn new(c: &mut Canvas, r: Rect, grid: (i32, i32)) -> Self {
        let stride = c.pix.width() as usize * 4;
        let middle = r.mid() as usize * stride + r.cx() as usize * 4;
        let background =
            u32::from_le_bytes(c.pix.data_mut()[middle..middle + 4].try_into().unwrap())
                & 0x00ff_ffff;
        let cols: Vec<usize> = (0..=grid.1)
            .filter(|_| grid.1 > 0)
            .map(|i| ((r.w - 1) * i / grid.1) as usize)
            .collect();
        let rows: Vec<i32> = (0..=grid.0)
            .filter(|_| grid.0 > 0)
            .map(|i| (r.h - 1) * i / grid.0)
            .collect();
        Self {
            cols,
            rows,
            background,
            line: (c.t.rule | 0xff00_0000).to_le_bytes(),
        }
    }
    pub fn draw_above(&self, c: &mut Canvas, r: Rect, skip: i32) {
        let pitch = c.pix.width() as usize;
        let y = r.y + skip;
        let line = self.line;
        let data = c.pix.data_mut().as_chunks_mut::<4>().0;
        for i in r.y..y {
            let start = i as usize * pitch + r.x as usize;
            let row = &mut data[start..start + r.w as usize];
            if self.rows.contains(&(i - r.y)) {
                row.fill(line)
            } else {
                for &x in &self.cols {
                    row[x] = line
                }
            }
        }
    }
    pub fn prepare(&self, raster: &mut Vec<u8>, w: usize, h: i32, skip: i32) {
        raster.resize(w * h as usize * 4, 0);
        let pixels = raster.as_chunks_mut::<4>().0;
        pixels.fill((self.background | 0xff00_0000).to_le_bytes());
        for yy in self.rows.iter().copied().filter(|&yy| yy >= skip) {
            pixels[(yy - skip) as usize * w..][..w].fill(self.line);
        }
    }
}

use super::*;

type Pixel = [u8; 4];

const BG: Pixel = [24, 49, 37, 255];
const GRID: Pixel = [115, 93, 47, 255];
const PAD: Pixel = [7, 8, 9, 255];
const PLOT: Rect = rect(11, 3, 83, 13);
const STRIDE: usize = 107;

fn row_color(x: usize, y: usize) -> Pixel {
    match (x + 5 * y) % 39 {
        0..=13 | 20 | 25..=31 => BG,
        17..=19 => [0, 255, 0, 255],
        32..=38 => [255, 0, 255, 255],
        _ => [x as u8, (255 - x) as u8, (x * y) as u8, 255],
    }
}

fn reference(x: usize, y: usize, offset: usize) -> Pixel {
    let read = |extra| {
        let value = row_color(x + offset / UNIT + extra, y);
        if value == BG && [0, 14, 33, 82].contains(&x) {
            GRID
        } else {
            value
        }
    };
    let f = offset % UNIT;
    let [a, b] = [read(0), read(1)];
    std::array::from_fn(|i| {
        ((a[i] as usize * (UNIT - f) + b[i] as usize * f + UNIT / 2) / UNIT) as u8
    })
}

fn check(buf: &[Pixel], offset: usize, cover: Rect) {
    for (i, &color) in buf.iter().enumerate() {
        let (x, y) = ((i % STRIDE) as i32, (i / STRIDE) as i32);
        let expected = if PLOT.contains((x, y)) && !cover.contains((x, y)) {
            reference((x - PLOT.x) as usize, (y - PLOT.y) as usize, offset)
        } else {
            PAD
        };
        assert_eq!(color, expected, "at ({x}, {y}), offset {offset}");
    }
}

fn sweep(cover: Rect) {
    let travel = Travel {
        end: 15 * UNIT + 197,
        span: Duration::from_secs(1),
        ..Travel::default()
    };
    let pitch = PLOT.w as usize + travel.extra();
    let src: Vec<_> = (0..pitch * PLOT.h as usize)
        .map(|i| row_color(i % pitch, i / pitch))
        .collect();
    let mut strip = Strip::new(
        PLOT,
        travel,
        vec![0, 14, 33, 82],
        u32::from_le_bytes(GRID),
        u32::from_le_bytes(BG),
    );
    let mut buf = vec![PAD; STRIDE * 19];
    assert!(strip.paint(src.as_flattened(), buf.as_flattened_mut(), STRIDE * 4));
    assert!(strip.protect(cover));
    for (i, px) in buf.iter_mut().enumerate() {
        if cover.contains(((i % STRIDE) as i32, (i / STRIDE) as i32)) {
            *px = PAD;
        }
    }
    let mut slots = [buf.clone(), buf];
    // Both signs of all colour deltas, a whole pixel, then missed frames.
    for (i, offset) in (0..=UNIT)
        .chain([511, 512, 670, 1870, 1871, travel.end])
        .enumerate()
    {
        let slot = usize::from(i % 3 == 0);
        strip.offset = offset;
        strip.sync(slots[slot].as_flattened_mut(), STRIDE * 4, slot);
        check(&slots[slot], offset, cover);
    }
}

#[test]
fn all_subpixel_phases_and_skipped_frames_match_scalar_sampling() {
    sweep(Rect::default());
    sweep(rect(30, 5, 25, 4));
}

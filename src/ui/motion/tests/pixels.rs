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

#[test]
fn reusing_a_plot_for_a_new_series_keeps_no_old_edges_or_clips() {
    let mut chart = Chart::new();
    for i in 0..=60 {
        chart.push(1000, if i % 2 == 0 { 98. } else { 6. }, 55.);
    }
    chart.paint((397, 131), 1., 1000, 0);
    chart.motion.protect(rect(150, 94, 122, 34));
    for (i, p) in chart.first.iter_mut().enumerate() {
        p.value = (i % 7) as f64 + 9.;
    }
    chart.second.clear();
    let mut fresh = Chart {
        sample: chart.sample,
        first: chart.first.clone(),
        ..Chart::new()
    };
    let mut a = chart.paint((397, 131), 1., 1000, 0);
    let mut b = fresh.paint((397, 131), 1., 1000, 0);
    assert!(a == b);
    for ms in [19, 53, 117, 651, 1100] {
        let now = chart.sample + Duration::from_millis(ms);
        let damage = chart.motion.scroll(&mut a, 397, now, 0);
        assert_eq!(damage, fresh.motion.scroll(&mut b, 397, now, 0));
        assert!(a == b, "stale pixels at {ms} ms");
    }
    chart.motion.start(None, 1000);
    chart.motion.finish_frame(&mut a, 397, chart.sample);
    assert!(chart.motion.previous.is_empty() && chart.motion.strips.is_empty());
}

#[test]
fn narrow_peaks_limit_transfers_and_cover_every_changed_pixel() {
    let mut chart = Chart::new();
    for i in 0..=64 {
        let value = if i == 34 { 99. } else { (i % 5) as f64 + 9. };
        chart.push(1000, value, value * 0.3);
    }
    let mut front = chart.paint((976, 317), 1., 1000, 0);
    let mut slots = [front.clone(), front.clone()];
    for (slot, ms) in [(0, 17), (1, 50), (1, 67), (0, 451), (1, 1100)] {
        let now = chart.sample + Duration::from_millis(ms);
        let next = &mut slots[slot];
        let damage = chart.motion.scroll(next, 976, now, slot);
        assert_eq!(damage.len(), 2);
        assert!(damage.iter().map(|r| r.w * r.h).sum::<i32>() < 976 * 317 * 3 / 4);
        // Emulate a compositor that copies only the announced rectangles.
        for r in damage {
            for y in r.y..r.bottom() {
                let i = (976 * y + r.x) as usize * 4;
                let span = i..i + r.w as usize * 4;
                front[span.clone()].copy_from_slice(&next[span]);
            }
        }
        assert!(front == *next, "missed pixels at {ms} ms");
    }
}

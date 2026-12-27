use super::*;

#[test]
fn scrolling_excludes_only_covered_pixels_in_both_buffers() {
    let mut m = Motion::default();
    let now = Instant::now();
    m.start_at(Some(now), 5000, now);
    let raster: Vec<u8> = (0..20u8)
        .cycle()
        .take(20 * 7)
        .flat_map(|x| [x, 0, 0, 255])
        .collect();
    let strip = Strip::new(
        rect(4, 3, 15, 7),
        m.travel(1., Duration::from_secs(5)),
        vec![0, 7, 14],
        0x333333,
        0x010101,
    );
    let mut pixels = vec![0; 24 * 14 * 4];
    m.add(strip, &raster, &mut pixels, 24 * 4);
    m.protect(rect(10, 5, 12, 2));
    m.protect(rect(8, 4, 4, 4));
    for y in 4..8 {
        for x in 8..12 {
            pixels[(y * 24 + x) * 4] = 255;
        }
    }
    let mut other = pixels.clone();
    let end = m.timeline.unwrap().end;
    assert_eq!(m.scroll(&mut pixels, 24, end, 0), vec![rect(4, 3, 15, 7)]);
    assert!(m.scroll(&mut other, 24, end, 1).is_empty());
    assert_eq!(pixels, other);
    assert_eq!(pixels[(5 * 24 + 9) * 4], 255);
    assert_eq!(pixels[(5 * 24 + 13) * 4], 9);
    assert_eq!(pixels[(5 * 24 + 5) * 4], 6);
    assert_eq!(pixels[(9 * 24 + 13) * 4], 14);
}

const BACKGROUND: [u8; 4] = 0xff101010u32.to_le_bytes();
const GRID: [u8; 4] = 0xff565678u32.to_le_bytes();
const COVER: Rect = rect(8, 3, 9, 4);

fn pattern(pitch: usize) -> Vec<[u8; 4]> {
    (0..pitch * 9)
        .map(|i| {
            if i % 17 < 6 {
                BACKGROUND
            } else {
                [(i * 3) as u8, 205, (i * 19) as u8, 255]
            }
        })
        .collect()
}

fn check_pixels(target: &[u8], source: &[[u8; 4]], offset: usize, ms: u64) {
    let pitch = source.len() / 9;
    for (i, p) in target.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % 31, i / 31);
        if COVER.contains((x as i32, y as i32)) {
            continue;
        }
        let read = |j| {
            let v = source[y * pitch + x + offset / UNIT + j];
            if v == BACKGROUND && x.is_multiple_of(15) {
                GRID
            } else {
                v
            }
        };
        let f = offset % UNIT;
        let expected: [u8; 4] = std::array::from_fn(|k| {
            ((read(0)[k] as usize * (UNIT - f)
                + read(usize::from(f != 0))[k] as usize * f
                + UNIT / 2)
                / UNIT) as u8
        });
        assert_eq!(p, &expected, "pixel {x},{y} at {ms} ms");
    }
}

#[test]
fn fractional_grid_and_occlusion_match_direct_sampling() {
    let mut motion = Motion::default();
    let t = Instant::now();
    motion.start_at(Some(t), 1000, t);
    let travel = motion.travel(7.5, Duration::from_secs(1));
    let pitch = 31 + travel.extra();
    let source = pattern(pitch);
    let mut pixels = vec![0; 31 * 9 * 4];
    let strip = Strip::new(
        rect(0, 0, 31, 9),
        travel,
        vec![0, 15, 30],
        0x565678,
        0x101010,
    );
    motion.add(strip, source.as_flattened(), &mut pixels, 31 * 4);
    motion.protect(COVER);
    let mut other = pixels.clone();
    let steps = [
        (7, 0),
        (39, 1),
        (112, 0),
        (580, 0),
        (597, 1),
        (701, 0),
        (1100, 1),
    ];
    for (ms, slot) in steps {
        let target = if slot == 0 { &mut pixels } else { &mut other };
        motion.scroll(target, 31, t + Duration::from_millis(ms), slot);
        let now = t + Duration::from_millis(ms);
        let offset = travel.offset(motion.timeline.unwrap().remaining(now));
        check_pixels(target, &source, offset, ms);
    }
}

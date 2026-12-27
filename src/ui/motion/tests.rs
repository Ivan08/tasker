use super::super::charts::{Plot, SECONDS};
use super::*;
use std::collections::VecDeque;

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

struct Chart {
    motion: Motion,
    fonts: Fonts,
    sample: Instant,
    first: VecDeque<Point>,
    second: VecDeque<Point>,
}

impl Chart {
    fn new() -> Self {
        Self {
            motion: Motion::default(),
            fonts: Fonts::default(),
            sample: Instant::now(),
            first: VecDeque::new(),
            second: VecDeque::new(),
        }
    }

    fn push(&mut self, ms: u64, value: f64, other: f64) {
        self.sample += Duration::from_millis(ms);
        for (samples, value) in [(&mut self.first, value), (&mut self.second, other)] {
            samples.push_back(Point {
                at: self.sample,
                value,
                break_before: ms > 6000,
            });
        }
    }

    fn paint(&mut self, w: u32, h: u32, scale: f32, interval: u64, elapsed: u64) -> Vec<u8> {
        let mut pixels = vec![0; (w * h * 4) as usize];
        let mut c = Canvas::new(&mut pixels, w, h, scale, &mut self.fonts, Theme::new(false));
        c.fill(c.size, 0x101010);
        c.motion = std::mem::take(&mut self.motion);
        c.motion.start_at(
            (interval > 0).then_some(self.sample),
            interval,
            self.sample + Duration::from_millis(elapsed),
        );
        let plot = Plot {
            r: c.size,
            now: self.sample,
            seconds: SECONDS,
            max: 100.,
        };
        plot.draw(
            &mut c,
            (Some(&self.first), 0xff0000),
            (Some(&self.second), 0x00ff00),
            (3, 6),
        );
        self.motion = c.motion;
        pixels
    }
}

#[test]
fn live_strokes_and_fill_reach_the_edge_on_every_frame() {
    // Includes a 500 ms interval narrower than a single miniature pixel,
    // a fractional scale and a delayed sample at the end of each run.
    for (w, h, scale, interval) in [
        (81, 38, 1., 500),
        (410, 80, 1., 1000),
        (620, 180, 1.25, 2000),
        (976, 316, 2., 5000),
    ] {
        let mut chart = Chart::new();
        chart.push(0, 68., 26.);
        chart.paint(w, h, scale, interval, 0);
        chart.push(interval + 17, 91., 11.);
        chart.paint(w, h, scale, interval, 0);
        chart.push(interval - 12, 72., 29.);
        let mut pixels = chart.paint(w, h, scale, interval, 0);
        let delay = Duration::from_millis(interval) + DISPLAY_RESERVE;
        let mut changed = 0;
        for i in 0..=65 {
            let time = chart.sample + delay * i / 64;
            let damage = chart.motion.scroll(&mut pixels, w, time, 0);
            changed += usize::from(!damage.is_empty());
            let edge = |channel: usize| {
                pixels
                    .chunks_exact(w as usize * 4)
                    .map(|r| r[r.len() - 4 + channel])
                    .max()
                    .unwrap()
            };
            assert!(edge(2) >= 160, "primary missing at {w} frame {i}");
            assert!(edge(1) >= 130, "secondary missing at {w} frame {i}");
            let fill = ((h / 2 * w + w - 1) * 4) as usize;
            assert!(
                pixels[fill + 2] > pixels[fill] + 8,
                "fill missing at {w} frame {i}"
            );
        }
        assert!(changed >= 62, "only {changed} distinct positions for {w}");
        assert_eq!(chart.motion.deadline(), None);
    }
}

#[test]
fn large_plots_and_thumbnails_share_ticks_across_alternating_buffers() {
    let start = Instant::now();
    let mut motion = Motion::default();
    motion.start_at(Some(start), 1000, start);
    let mut initial = vec![0; 32 * 3 * 4];
    for (row, speed) in [16., 7., 1.35].into_iter().enumerate() {
        let travel = motion.travel(speed, Duration::from_secs(2));
        let source: Vec<_> = (0..32 + travel.extra())
            .flat_map(|x| [((x % 3) * 120) as u8, 0, 0, 255])
            .collect();
        let strip = Strip::new(rect(0, row as i32, 32, 1), travel, vec![], 0, 0);
        motion.add(strip, &source, &mut initial, 32 * 4);
    }

    let mut buffers = [initial.clone(), initial];
    for i in 1..=60 {
        let slot = i % 2;
        let now = motion.deadline().unwrap();
        let updates = motion.scroll(&mut buffers[slot], 32, now, slot);
        for (row, divisor) in [1, 2, 4].into_iter().enumerate() {
            let due = i % divisor == 0;
            assert_eq!(updates.iter().any(|r| r.y == row as i32), due);
            // Even when this strip isn't due, the back buffer must show
            // the same thumbnail as the front buffer, never an older one.
            let pixels = row * 128..(row + 1) * 128;
            assert_eq!(buffers[0][pixels.clone()] != buffers[1][pixels], due);
        }
    }
    let elapsed = motion.at.unwrap() - start;
    assert!(elapsed.abs_diff(Duration::from_secs(1)) < Duration::from_micros(1));
}

#[test]
fn sparse_scroll_matches_a_full_paint_even_if_a_buffer_skips_frames() {
    let mut chart = Chart::new();
    for n in 0..=64 {
        chart.push(
            1000,
            (n * 11 % 95) as f64,
            if n % 15 == 0 { 53. } else { 23. },
        );
    }
    let first = chart.paint(397, 79, 1., 1000, 0);
    let mut buffers = [first.clone(), first];
    let mut motion = std::mem::take(&mut chart.motion);
    for (ms, slot) in [
        (16, 0),
        (32, 1),
        (64, 1),
        (91, 0),
        (154, 0),
        (700, 1),
        (998, 1),
        (1100, 0),
    ] {
        let at = chart.sample + Duration::from_millis(ms);
        motion.scroll(&mut buffers[slot], 397, at, slot);
        let expected = chart.paint(397, 79, 1., 1000, ms);
        let diff = buffers[slot]
            .iter()
            .zip(expected)
            .filter(|(a, b)| **a != *b)
            .count();
        assert_eq!(diff, 0, "stale buffer {slot} at {ms} ms");
    }
}

#[test]
fn stale_data_and_long_breaks_stay_empty_and_pause_stops_the_clock() {
    let mut chart = Chart::new();
    for ms in [0, 1000, 9000, 1000] {
        chart.push(ms, 63., 21.);
    }
    let mut pixels = chart.paint(600, 60, 1., 1000, 0);
    let has_line = |buf: &[u8], x: usize| {
        buf.as_chunks::<{ 600 * 4 }>()
            .0
            .iter()
            .any(|row| row[x * 4 + 1] > 120 || row[x * 4 + 2] > 120)
    };
    assert!(!has_line(&pixels, 550));
    chart
        .motion
        .scroll(&mut pixels, 600, chart.sample + Duration::from_secs(1), 0);
    assert!(!has_line(&pixels, 550));
    assert!(has_line(&pixels, 599));
    chart.sample += Duration::from_secs(7);
    let paused = chart.paint(600, 60, 1., 0, 0);
    assert!(has_line(&paused, 525));
    assert!(!has_line(&paused, 599));
    assert_eq!(chart.motion.deadline(), None);
}

#[test]
fn a_new_peak_does_not_redraw_the_previous_slope() {
    // At 976 px the next sample advances by a non-integral number of
    // pixels. Compare the same instant just before and after the reading.
    let mut chart = Chart::new();
    for value in [41., 60., 22., 14., 85.] {
        chart.push(1000, value, 5.);
    }
    let previous = chart.paint(976, 180, 1., 1000, 1000);
    chart.push(1000, 16., 5.);
    let refreshed = chart.paint(976, 180, 1., 1000, 0);
    // New stroke caps can reach a few pixels beyond the sample.
    let diffs = previous
        .as_chunks::<{ 976 * 4 }>()
        .0
        .iter()
        .zip(refreshed.as_chunks::<{ 976 * 4 }>().0)
        .flat_map(|(a, b)| a[..972 * 4].iter().zip(&b[..972 * 4]))
        .filter(|(a, b)| a.abs_diff(**b) > 5)
        .count();
    assert_eq!(diffs, 0, "the past changed when the next point arrived");
}

#[test]
fn first_live_point_is_visible_after_startup_and_a_real_pause() {
    let mut chart = Chart::new();
    for dt in [0, 9000] {
        chart.push(dt, 75., 25.);
        let first = chart.paint(600, 60, 1., 1000, 0);
        let edge_has_color = |i: usize| {
            first
                .as_chunks::<2400>()
                .0
                .iter()
                .any(|row| row[row.len() - 4 + i] >= 180)
        };
        assert!(
            edge_has_color(2) && edge_has_color(1),
            "lost sample after {dt} ms"
        );
        assert_eq!(chart.motion.deadline(), None);
    }
}

#[test]
fn a_full_minute_of_constant_values_needs_no_frame_timer() {
    let mut chart = Chart::new();
    for _ in 0..=65 {
        chart.push(1000, 49., 0.);
    }
    let pixels = chart.paint(411, 80, 1., 1000, 200);
    assert_eq!(chart.motion.deadline(), None);
    assert!(
        pixels
            .as_chunks::<{ 411 * 4 }>()
            .0
            .iter()
            .any(|row| row[2] >= 160 && row[410 * 4 + 2] >= 160)
    );
}

#[test]
fn fractional_grid_and_occlusion_match_direct_sampling() {
    let mut motion = Motion::default();
    let t = Instant::now();
    motion.start_at(Some(t), 1000, t);
    let travel = motion.travel(7.5, Duration::from_secs(1));
    let pitch = 31 + travel.extra();
    let background = 0xff101010u32.to_le_bytes();
    let grid = 0xff565678u32.to_le_bytes();
    let source: Vec<_> = (0..pitch * 9)
        .map(|i| {
            if i % 17 < 6 {
                background
            } else {
                [(i * 3) as u8, 205, (i * 19) as u8, 255]
            }
        })
        .collect();
    let mut pixels = vec![0; 31 * 9 * 4];
    let strip = Strip::new(
        rect(0, 0, 31, 9),
        travel,
        vec![0, 15, 30],
        0x565678,
        0x101010,
    );
    motion.add(strip, source.as_flattened(), &mut pixels, 31 * 4);
    let cover = rect(8, 3, 9, 4);
    motion.protect(cover);
    let mut other = pixels.clone();
    for (ms, slot) in [
        (7, 0),
        (39, 1),
        (112, 0),
        (580, 0),
        (597, 1),
        (701, 0),
        (1100, 1),
    ] {
        let target = if slot == 0 { &mut pixels } else { &mut other };
        motion.scroll(target, 31, t + Duration::from_millis(ms), slot);
        let offset = travel.offset(
            motion
                .timeline
                .unwrap()
                .remaining(t + Duration::from_millis(ms)),
        );
        for (i, p) in target.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % 31, i / 31);
            if cover.contains((x as i32, y as i32)) {
                continue;
            }
            let read = |j| {
                let v = source[y * pitch + x + offset / UNIT + j];
                if v == background && x.is_multiple_of(15) {
                    grid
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
}

#[test]
fn the_clock_keeps_moving_while_the_sample_is_in_flight() {
    let mut chart = Chart::new();
    for v in [28., 63., 39., 80., 25., 70.] {
        chart.push(1000, v, 10.);
    }
    let at = chart.sample;
    let mut pixels = chart.paint(973, 110, 1., 1000, 0);
    let elapsed = Duration::from_millis(1075);
    let before = chart.motion.shift(rect(0, 0, 973, 110));
    let damage = chart.motion.scroll(&mut pixels, 973, at + elapsed, 0);
    assert!(!damage.is_empty() && chart.motion.deadline().is_some());
    let after = chart.motion.shift(rect(0, 0, 973, 110));
    assert!((before - after - 973. * elapsed.as_secs_f32() / 60.).abs() < 0.01);
    chart.push(1007, 42., 15.);
    let refreshed = chart.paint(973, 110, 1., 1000, 68);
    // Compare the same physical time before and after a delayed delivery.
    for (a, b) in pixels
        .as_chunks::<{ 973 * 4 }>()
        .0
        .iter()
        .zip(refreshed.as_chunks::<{ 973 * 4 }>().0)
    {
        assert!(
            a[..968 * 4]
                .iter()
                .zip(&b[..968 * 4])
                .all(|(a, b)| a.abs_diff(*b) <= 5)
        );
    }
}

#[test]
fn interval_changes_and_late_samples_do_not_move_history_backwards() {
    let origin = Instant::now();
    for (old_ms, new_ms, dt, latency) in [
        (500, 5000, 360, 15),
        (5000, 500, 620, 25),
        (1000, 1000, 1003, 295),
    ] {
        let old = Timeline::new(None, origin, old_ms, origin);
        let sample = origin + Duration::from_millis(dt);
        let now = sample + Duration::from_millis(latency);
        let next = Timeline::new(Some(old), sample, new_ms, now);
        let age = next.remaining(now);
        let before = (sample - old.sample) + old.remaining(now);
        assert!(age.abs_diff(before) <= Duration::from_nanos(1));
        assert!(next.rate > 0. && next.rate <= 2.);
        let again = Timeline::new(Some(next), sample, new_ms, now + Duration::from_millis(37));
        assert_eq!(next.end, again.end);
        assert_eq!(next.rate, again.rate);
        assert!(next.remaining(now + Duration::from_millis(40)) < next.remaining(now));
    }
}

#[test]
fn full_frame_sync_seeds_both_slots_at_presentation_time() {
    let mut chart = Chart::new();
    for value in [19., 75., 16., 50.] {
        chart.push(1000, value, 2.);
    }
    let mut pixels = chart.paint(790, 86, 1., 1000, 0);
    let at = chart.sample + Duration::from_millis(55);
    chart.motion.finish_frame(&mut pixels, 790, at);
    let mut other = pixels.clone();
    assert!(chart.motion.deadline().unwrap() > at);
    let t = at + Duration::from_millis(34);
    chart.motion.scroll(&mut pixels, 790, t, 0);
    chart.motion.scroll(&mut other, 790, t, 1);
    assert_eq!(other, pixels);
    assert_eq!(pixels, chart.paint(790, 86, 1., 1000, 89));
}

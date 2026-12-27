use super::super::charts::{Plot, SECONDS};
use super::*;
use std::collections::VecDeque;

mod clock;
mod occlusion;
mod pixels;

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

    fn paint(&mut self, (w, h): (u32, u32), scale: f32, interval: u64, elapsed: u64) -> Vec<u8> {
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

fn check_edge(pixels: &[u8], w: u32, h: u32, i: u32) {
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
        chart.paint((w, h), scale, interval, 0);
        chart.push(interval + 17, 91., 11.);
        chart.paint((w, h), scale, interval, 0);
        chart.push(interval - 12, 72., 29.);
        let mut pixels = chart.paint((w, h), scale, interval, 0);
        let delay = Duration::from_millis(interval) + DISPLAY_RESERVE;
        let mut changed = 0;
        for i in 0..=65 {
            let time = chart.sample + delay * i / 64;
            let damage = chart.motion.scroll(&mut pixels, w, time, 0);
            changed += usize::from(!damage.is_empty());
            check_edge(&pixels, w, h, i);
        }
        assert!(changed >= 62, "only {changed} distinct positions for {w}");
        assert_eq!(chart.motion.deadline(), None);
    }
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
    let first = chart.paint((397, 79), 1., 1000, 0);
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
        let expected = chart.paint((397, 79), 1., 1000, ms);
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
    let mut pixels = chart.paint((600, 60), 1., 1000, 0);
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
    let paused = chart.paint((600, 60), 1., 0, 0);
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
    let previous = chart.paint((976, 180), 1., 1000, 1000);
    chart.push(1000, 16., 5.);
    let refreshed = chart.paint((976, 180), 1., 1000, 0);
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
        let first = chart.paint((600, 60), 1., 1000, 0);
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
    let pixels = chart.paint((411, 80), 1., 1000, 200);
    assert_eq!(chart.motion.deadline(), None);
    assert!(
        pixels
            .as_chunks::<{ 411 * 4 }>()
            .0
            .iter()
            .any(|row| row[2] >= 160 && row[410 * 4 + 2] >= 160)
    );
}

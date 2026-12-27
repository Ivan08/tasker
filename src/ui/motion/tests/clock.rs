use super::*;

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
fn the_clock_keeps_moving_while_the_sample_is_in_flight() {
    let mut chart = Chart::new();
    for v in [28., 63., 39., 80., 25., 70.] {
        chart.push(1000, v, 10.);
    }
    let at = chart.sample;
    let mut pixels = chart.paint((973, 110), 1., 1000, 0);
    let elapsed = Duration::from_millis(1075);
    let before = chart.motion.shift(rect(0, 0, 973, 110));
    let damage = chart.motion.scroll(&mut pixels, 973, at + elapsed, 0);
    assert!(!damage.is_empty() && chart.motion.deadline().is_some());
    let after = chart.motion.shift(rect(0, 0, 973, 110));
    assert!((before - after - 973. * elapsed.as_secs_f32() / 60.).abs() < 0.01);
    chart.push(1007, 42., 15.);
    let refreshed = chart.paint((973, 110), 1., 1000, 68);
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
    let mut pixels = chart.paint((790, 86), 1., 1000, 0);
    let at = chart.sample + Duration::from_millis(55);
    chart.motion.finish_frame(&mut pixels, 790, at);
    let mut other = pixels.clone();
    assert!(chart.motion.deadline().unwrap() > at);
    let t = at + Duration::from_millis(34);
    chart.motion.scroll(&mut pixels, 790, t, 0);
    chart.motion.scroll(&mut other, 790, t, 1);
    assert_eq!(other, pixels);
    assert_eq!(pixels, chart.paint((790, 86), 1., 1000, 89));
}

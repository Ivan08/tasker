use super::*;

#[test]
fn animation_changes_only_graph_pixels_and_stops_on_pause() {
    let mut app = App::new(Page::Performance, 5000, false, 1.);
    let base = Instant::now() - Duration::from_secs(50);
    for n in 0..=10 {
        let mut snap = frame(app.page);
        snap.at = base + Duration::from_secs(n * 5);
        snap.system.cpu.usage = (n * 7) as f64;
        snap.system.cpu.kernel = (n * 2) as f64;
        app.accept(snap);
    }
    let mut pixels = vec![0; 1360 * 850 * 4];
    app.paint(&mut pixels, 1360, 850, 1.);
    let before = pixels.clone();
    let t = app.animation_deadline().unwrap();
    let changed = app
        .motion
        .scroll(&mut pixels, 1360, t + Duration::from_millis(450), 0);
    assert_ne!(before, pixels);
    assert!(!changed.is_empty());
    for (n, (a, b)) in before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            let at = ((n % 1360) as i32, (n / 1360) as i32);
            assert!(changed.iter().any(|r| r.contains(at)));
        }
    }
    let mut alternate = before;
    app.motion
        .scroll(&mut alternate, 1360, t + Duration::from_millis(450), 1);
    assert_eq!(alternate, pixels);
    app.execute(Cmd::Control(ControlOp::Pause));
    app.paint(&mut pixels, 1360, 850, 1.);
    assert!(app.animation_deadline().is_none());
}

#[test]
fn background_frames_preserve_the_same_minute_on_all_charts() {
    let mut app = App::new(Page::Performance, 1000, false, 1.);
    let start = Instant::now() - Duration::from_secs(70);
    for n in 0..=70 {
        let snap = background_snapshot(start, n);
        if (10..52).contains(&n) {
            app.record_background(&snap);
            assert_eq!(app.snap.at, start + Duration::from_secs(9));
        } else {
            app.accept(snap);
        }
    }
    let h = &app.history;
    let sensors = &h.sensors[&Device::Cpu];
    for line in [
        h.line(Series::Cpu).unwrap(),
        &h.devices[&Device::Memory],
        &h.devices[&Device::Gpu("card1".into())],
        &h.devices[&Device::Battery("BAT0".into())],
        &h.tracks[&Device::Gpu("card1".into())][1],
        &h.tracks[&Device::Disk("test".into())][0],
        &h.tracks[&Device::Disk("test".into())][1],
        &sensors[&Sensor::PackageTemp],
        &sensors[&Sensor::CpuClock],
        &sensors[&Sensor::CoreTemp(0, 4)],
    ] {
        assert!(line.len() >= 61 && line.iter().all(|p| !p.break_before));
        assert_eq!(line.back().unwrap().at, app.snap.at);
        assert!(line.front().unwrap().at <= app.snap.at - WINDOW);
    }
}

fn background_snapshot(start: Instant, n: u64) -> Snapshot {
    let mut snap = frame(Page::Performance);
    snap.at = start + Duration::from_secs(n);
    snap.system.cpu.usage = n as f64;
    snap.system.cpu.mhz = 1400. + n as f64;
    snap.system.cpu_temp = Some(60.);
    snap.system.batteries.push(linux::Battery {
        name: "BAT0".into(),
        model: "Test".into(),
        status: "Charging".into(),
        percent: 77,
        cycles: None,
        watts: None,
        health: None,
        wh: None,
        full_wh: None,
    });
    snap.system.core_temps = vec![(0, 4, 55.)];
    snap.system.disks.push(linux::Disk {
        name: "test".into(),
        rates: linux::Rates {
            input: 5.,
            output: 10.,
        },
        ..Default::default()
    });

    snap
}

#[test]
fn scrolling_keeps_the_tooltip_pixels_and_updates_the_hovered_chart() {
    let mut app = App::new(Page::Performance, 5000, false, 1.);
    let base = Instant::now() - Duration::from_secs(50);
    for n in 0..=10 {
        let mut snap = frame(app.page);
        snap.at = base + Duration::from_secs(n * 5);
        snap.system.cpu.usage = if n % 2 == 0 { 14. } else { 77. };
        app.accept(snap);
    }
    let mut pixels = vec![0; 1360 * 850 * 4];
    app.paint(&mut pixels, 1360, 850, 1.);
    let r = hit_rect(&app, Cmd::Plot(PlotOp::Chart));
    app.motion(r.cx(), r.mid());
    app.paint(&mut pixels, 1360, 850, 1.);
    let mut alternate = pixels.clone();
    let t = app.animation_deadline().unwrap();
    let changes = app
        .motion
        .scroll(&mut pixels, 1360, t + Duration::from_millis(450), 0);

    assert_moving_chart(&changes, r, &pixels, &alternate);
    app.motion
        .scroll(&mut alternate, 1360, t + Duration::from_millis(450), 1);
    assert_eq!(alternate, pixels);
    // Stress alternating compositor buffers when some strips move and others stay put.
    for i in 1..=15 {
        let time = t + Duration::from_millis(450 + i * 120);
        app.motion.scroll(&mut alternate, 1360, time, 1);
        app.motion.scroll(&mut pixels, 1360, time, 0);
        assert_eq!(alternate, pixels);
    }
}

fn assert_moving_chart(changes: &[Rect], r: Rect, pixels: &[u8], alternate: &[u8]) {
    // Only the moving part of the hovered plot needs a compositor update.
    let chart = changes
        .iter()
        .find(|b| b.contains((r.cx(), r.mid())))
        .unwrap();
    assert!(chart.x > r.x && chart.right() <= r.right());
    assert!(chart.y >= r.y && chart.bottom() <= r.bottom());
    assert!((chart.y..chart.bottom()).any(|y| {
        let start = ((y * 1360 + chart.x) * 4) as usize;
        let end = start + chart.w as usize * 4;
        pixels[start..end] != alternate[start..end]
    }));
}

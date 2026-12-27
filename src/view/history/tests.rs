use super::*;
#[test]
fn tolerate_short_misses_but_keep_long_pauses() {
    let mut line = VecDeque::new();
    let start = Instant::now();
    let at = |n| start + Duration::from_millis(n);
    push(&mut line, start, 30.);
    push(&mut line, at(5000), 40.);
    push(&mut line, at(7000), 50.);
    push(&mut line, at(7010), 51.);
    push(&mut line, at(20000), 65.);
    assert_eq!(line.len(), 4);
    assert!(!line[1].break_before);
    assert!(!line[2].break_before && line[3].break_before);
}
#[test]
fn nvidia_vram_survives_without_drm_and_video_load_is_visible() {
    use crate::linux::{Gpu, Page, System};
    let mut hist = History::default();
    let key = Device::Gpu("card2".into());
    let mut snap = Snapshot {
        at: Instant::now(),
        page: Page::Performance,
        processes: vec![],
        connections: vec![],
        warning: None,
        system: System {
            gpus: vec![Gpu {
                name: "card2".into(),
                driver: "nvidia".into(),
                vram: Some(1000),
                busy: Some(0.),
                engines: vec![("nvenc".into(), 5.)],
                ..Default::default()
            }],
            ..Default::default()
        },
    };
    for i in 0..=60 {
        snap.system.gpus[0].vram_used = Some(i);
        hist.record(&snap);
        snap.at += Duration::from_secs(1);
    }
    let pair = &hist.tracks[&key];
    assert!(pair[0].is_empty());
    assert_eq!(pair[1].len(), 61);
    assert_eq!(pair[1][60].value, 6.);
    assert_eq!(hist.devices[&key][60].value, 5.);
    assert_eq!(hist.sensors[&key][&Sensor::Activity][60].value, 0.);
}
#[test]
fn bounded_time_not_frame_count() {
    let start = Instant::now();
    let mut line = VecDeque::new();
    for n in 0..500 {
        push(&mut line, start + Duration::from_millis(n * 500), n as f64);
    }
    assert_eq!(line.len(), 132);
    assert_eq!(line.back().unwrap().value, 499.);
}

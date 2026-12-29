use super::clients::assign_samples;
use super::region::{SEQ_START, published};
use super::telemetry::{mhz, watts};
use super::*;
use std::time::Duration;

fn moment(wall: u64) -> Moment {
    Moment {
        wall,
        at: Instant::now(),
    }
}

#[test]
fn known_versions_and_backports() {
    assert_eq!(Layout::new("595.112.07").unwrap().clients, Some(2624));
    assert_eq!(Layout::new("595.58.03").unwrap().clients, Some(2616));
    assert_eq!(Layout::new("580.126.09").unwrap().power, 2416);
    assert_eq!(Layout::new("580.196.11").unwrap().power, 2424);
    assert!(Layout::new("999.01").is_none());
    assert!(Layout::new("").is_none());
}
#[test]
fn reject_unpublished_blocks() {
    assert!(!published(0));
    assert!(!published(u64::MAX));
    assert!(!published(SEQ_START + 1));
    assert!(published(SEQ_START + 4));
    assert!(published(123));
}
#[test]
fn interpret_layout_and_filter_sentinels() {
    let mut words = [0u64; 394];
    let now = 100_000_000_000;
    let l = Layout::new("595.112.07").unwrap();
    words[2] = SEQ_START + 4;
    words[3] = 15984 << 20;
    words[4] = 15185 << 20;
    words[1992 / 8] = now;
    words[2000 / 8] = 23 | (52 << 32);
    words[2312 / 8] = now;
    words[2320 / 8] = 66 * 256;
    words[2440 / 8] = now;
    words[2448 / 8] = 22400;
    words[2280 / 8] = now;
    words[2288 / 8] = 256;
    let mut g = Gpu {
        vram: Some(16384 << 20),
        ..Default::default()
    };
    let r = Region {
        ptr: NonNull::from(&mut words).cast(),
        len: l.len,
        now: moment(now),
        freshness: &Freshness::default(),
    };
    r.read_into(l, &mut g, false);
    assert_eq!(
        (g.busy, g.mem_busy, g.temp, g.watts, g.pstate),
        (Some(23.), Some(52.), Some(66.), Some(22.4), Some(8))
    );
    assert_eq!(g.vram_used, Some(799 << 20));
    assert_eq!(g.vram_reserved, Some(400 << 20));
    assert_eq!(r.block::<2>(l.len - 8), None);
    assert_eq!(r.block::<1>(3), None);
    assert_eq!(watts(u32::MAX), None);
    assert_eq!(mhz(u32::MAX, Some(u32::MAX)), None);
}
#[test]
fn client_samples_are_time_weighted_and_not_summed_across_engines() {
    let mut data = [0u32; 130];
    let now = 1_000_000_000;
    data[0] = now;
    data[6] = 10000;
    data[8] = 42;
    data[10] = 8000;
    data[12] = 42;
    data[26] = now - 200_000_000;
    data[32] = 4000;
    data[34] = 17;
    let mut g = Gpu::default();
    assign_samples(&data, now as u64, &mut g);
    assert_eq!(g.clients[&42].busy, Some(50.));
    assert_eq!(g.clients[&17].busy, Some(20.));
}

#[test]
fn client_batch_stays_consistent_between_polls_and_expires_as_a_unit() {
    let l = Layout::new("595.112.07").unwrap();
    let index = l.clients.unwrap() / 8;
    let published = 100_000_000_000u64;
    let mut words = [0u64; 394];
    for i in 0..5 {
        let base = index + 1 + 13 * i;
        words[base] = published - 900_000_000 + i as u64 * 200_000_000;
        words[base + 3] = (i as u64 + 1) * 1000;
        words[base + 4] = 42;
    }
    let mut busy = |header, age| {
        words[index] = header;
        let region = Region {
            ptr: NonNull::from(&mut words).cast(),
            len: l.len,
            now: moment(published + age),
            freshness: &Freshness::default(),
        };
        let mut gpu = Gpu::default();
        region.read_into(l, &mut gpu, true);
        gpu.clients.get(&42).and_then(|c| c.busy)
    };
    // A 500 ms GUI interval can see the same delayed driver batch twice.
    for stamp in [published, SEQ_START + 4] {
        for age in [1_450_000_000, 1_950_000_000, 2_450_000_000] {
            assert_eq!(busy(stamp, age), Some(30.));
        }
        assert_eq!(busy(stamp, 5_100_000_000), None);
    }
    // Do not attribute an old client's readings to a fresh publication.
    assert_eq!(busy(published + 3_000_000_000, 3_000_000_000), None);
    assert_eq!(busy(SEQ_START + 3, 0), None);
}

#[test]
fn drifting_driver_clock_keeps_live_readings_and_drops_frozen_ones() {
    let l = Layout::new("595.112.07").unwrap();
    let mut words = [0u64; 394];
    let start = Instant::now();
    let wall = 1_000_000_000_000u64;
    let freshness = Freshness::default();
    // Clocks may differ in either direction, or the driver's may be reset.
    let mut read = |stamp: u64, seconds: u64| {
        words[l.perf / 8] = stamp;
        words[l.perf / 8 + 1] = 23;
        // Per-process samples are dated even if their block is only numbered.
        let clients = l.clients.unwrap() / 8;
        words[clients] = SEQ_START + 4;
        words[clients + 1] = stamp;
        words[clients + 4] = 1000;
        words[clients + 5] = 42;
        let region = Region {
            ptr: NonNull::from(&mut words).cast(),
            len: l.len,
            now: Moment {
                wall: wall + seconds * 1_000_000_000,
                at: start + Duration::from_secs(seconds),
            },
            freshness: &freshness,
        };
        let mut gpu = Gpu::default();
        region.read_into(l, &mut gpu, true);
        (gpu.busy, gpu.clients.get(&42).and_then(|c| c.busy))
    };
    let live = (Some(23.), Some(10.));
    let behind = wall - 145_000_000_000;
    assert_eq!(read(behind, 0), (None, None));
    assert_eq!(read(behind + 1_000_000_000, 1), live);
    assert_eq!(read(behind + 1_000_000_000, 5), live);
    assert_eq!(read(behind + 1_000_000_000, 6), (None, None));
    assert_eq!(read(wall + 60_000_000_000, 7), live);
    assert_eq!(read(behind, 8), live);
}

use super::host::memory;
use super::topology::core_ranges;
use super::*;
#[test]
fn live_sensor_cache_refreshes_after_delivery_and_only_when_due() {
    let start = Instant::now();
    // Empty fixture topology, with a reading left in the previous cache.
    let mut reader = Reader {
        discovered: Some(start),
        slow_at: Some(start - std::time::Duration::from_secs(10)),
        disk_temps: HashMap::from([("disk".into(), 42.)]),
        ..Reader::default()
    };
    reader.read(start, true, true).unwrap();
    assert_eq!(reader.disk_temps.get("disk"), Some(&42.));
    assert!(reader.temperatures_due);
    reader.refresh_slow_sensors();
    assert!(!reader.temperatures_due && reader.disk_temps.is_empty());
    reader
        .read(start + std::time::Duration::from_secs(1), true, true)
        .unwrap();
    assert!(!reader.temperatures_due);

    // A synchronous caller still gets the new cache in the same sample.
    reader.disk_temps.insert("disk".into(), 42.);
    reader.slow_at = Some(start - std::time::Duration::from_secs(10));
    reader
        .read(start + std::time::Duration::from_secs(2), true, false)
        .unwrap();
    assert!(reader.disk_temps.is_empty() && !reader.temperatures_due);
}

#[test]
fn hybrid_cpu_ranges_preserve_sparse_ids() {
    let ranges: Vec<_> = core_ranges("0-3,6,9-10,15-11,x,99\n", CoreKind::Efficiency)
        .map(|(r, kind)| {
            assert_eq!(kind, CoreKind::Efficiency);
            r
        })
        .collect();
    assert_eq!(ranges, [0..=3, 6..=6, 9..=10, 99..=99]);
    assert_eq!(core_ranges("", CoreKind::Performance).count(), 0);
}
#[test]
fn cpu_excludes_guest_and_counts_idle_iowait() {
    let (id, ticks) = Ticks::parse("cpu12 20 2 12 50 10 1 4 1 15 1").unwrap();
    assert_eq!(id, Some(12));
    let (cpu, total) = ticks.delta(Some(Ticks::default()));
    assert_eq!(total, 100);
    assert_eq!(cpu.usage, 40.);
    assert_eq!(cpu.kernel, 17.);
    assert_eq!(ticks.delta(None).0.usage, 0.);
}
#[test]
fn mem_available_is_not_free() {
    let data = memory(
        "MemTotal: 1000 kB\nMemFree: 50 kB\nMemAvailable: 600 kB\nCached: 400 kB\nSReclaimable: 20 kB",
    );
    assert_eq!(data.used(), 400 * 1024);
    assert_eq!(data.percent(), 40.);
    assert_eq!(data.cache, 420 * 1024);
    assert_eq!(
        memory("MemTotal: 1000 kB\nMemFree: 20 kB\nBuffers: 80 kB").used(),
        900 * 1024
    );
}
#[test]
fn disk_uses_sectors_and_ignores_partitions() {
    let mut reader = Reader::default();
    reader.topology.disks.insert(
        "sda".into(),
        DiskInfo {
            model: String::new(),
            capacity: 0,
            kind: "HDD",
            physical: true,
            sensor: None,
        },
    );
    let old = reader.disks("8 0 sda 10 0 40 3 10 0 80 10 0 100 0", 2.);
    assert_eq!(old[0].rates.input, 0.);
    let disks = reader.disks(
        "8 0 sda 14 0 50 8 12 0 100 11 2 600 0\n8 1 sda1 14 0 50 8 12 0 100 11 2 600 0",
        2.,
    );
    assert_eq!(disks.len(), 1);
    assert_eq!(disks[0].rates.output, 5120.);
    assert_eq!(disks[0].busy, 25.);
    assert_eq!(disks[0].latency_ms, 1.);
}
#[test]
fn rates_reset_and_net_excludes_loopback_and_vpn() {
    let mut r = Reader::default();
    r.network("eth9: 100 0 0 0 0 0 0 0 150 1 0 0 0 0 0 0", 1.);
    let mut net = r.network("eth9: 20 0 0 0 0 0 0 0 250 1 0 0 0 0 0 0", 2.);
    net[0].physical = true;
    net[0].up = true;
    net.push(Nic {
        name: "tun0".into(),
        rates: Rates {
            input: 300.,
            output: 200.,
        },
        ..Nic::default()
    });
    let system = System {
        net,
        ..System::default()
    };
    assert_eq!(system.net_rates().total(), 50.);
}

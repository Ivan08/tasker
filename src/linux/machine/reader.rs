use super::{
    Reader, System, Topology,
    cpu::core_sensors,
    host::{host, memory},
    sensors::{battery, temperature},
};
use crate::linux::read_trim;
use std::{fs, io, sync::Arc, time::Instant};

impl Reader {
    // A sysfs read can block for hundreds of milliseconds on an embedded
    // controller. In the GUI, refresh existing caches between samples.
    pub fn refresh_slow_sensors(&mut self) {
        if std::mem::take(&mut self.battery_due) {
            self.batteries = self
                .topology
                .battery
                .iter()
                .filter_map(|path| battery(path))
                .collect();
        }
        if std::mem::take(&mut self.temperatures_due) {
            self.disk_temps = self
                .topology
                .disks
                .iter()
                .filter_map(|(name, info)| {
                    let t = info.sensor.as_ref().and_then(temperature)?;
                    Some((name.clone(), t))
                })
                .collect();
        }
    }

    pub fn read(
        &mut self,
        now: Instant,
        sensors: bool,
        defer_slow: bool,
    ) -> io::Result<(System, u64)> {
        let dt = self
            .last
            .map_or(0.0, |old| now.duration_since(old).as_secs_f64());
        let stat = fs::read_to_string("/proc/stat")?;
        let memory = memory(&fs::read_to_string("/proc/meminfo")?);

        self.update_topology(now, sensors, defer_slow);
        let mut s = System {
            host: self.host.get_or_insert_with(|| Arc::new(host())).clone(),
            uptime: read_trim("/proc/uptime")
                .split('.')
                .next()
                .and_then(|word| word.parse().ok())
                .unwrap_or_default(),
            memory,
            ..System::default()
        };

        load(&mut s);
        let ticks = self.cpu(&mut s, &stat);
        self.temperatures(&mut s);
        self.power(&mut s, dt);
        let diskstats = read_trim("/proc/diskstats");
        s.disks = self.disks(&diskstats, dt);
        let net = read_trim("/proc/net/dev");
        s.net = self.network(&net, dt);
        s.batteries = self.batteries.clone();
        self.last = Some(now);
        Ok((s, ticks))
    }

    fn update_topology(&mut self, now: Instant, sensors: bool, defer_slow: bool) {
        let mut immediate = !defer_slow;
        if self
            .discovered
            .is_none_or(|old| now.duration_since(old).as_secs() >= 10)
        {
            let topology = Topology::discover();
            // The first sample and a hotplug should expose the current devices
            // immediately. Never assign cached values to a replacement.
            immediate |= self.discovered.is_none() || topology.battery != self.topology.battery;
            if topology.disks != self.topology.disks {
                self.slow_at = None;
                self.disk_temps.clear();
            }
            self.topology = topology;
            self.core_sensors = core_sensors();
            self.battery_due = true;
            self.discovered = Some(now);
        }
        // Disk temperatures can wake a device. Only poll on the relevant page.
        if sensors
            && self
                .slow_at
                .is_none_or(|old| now.duration_since(old).as_secs() >= 10)
        {
            immediate |= self.slow_at.is_none();
            self.temperatures_due = true;
            self.slow_at = Some(now);
        }
        if immediate {
            self.refresh_slow_sensors();
        }
    }
}

fn load(s: &mut System) {
    let load = read_trim("/proc/loadavg");
    let mut words = load.split_ascii_whitespace();
    for (slot, word) in s.load.iter_mut().zip(&mut words) {
        *slot = word.parse().unwrap_or_default();
    }
    s.threads = words
        .next()
        .and_then(|s| s.split_once('/'))
        .and_then(|(_, total)| total.parse().ok())
        .unwrap_or_default();
}

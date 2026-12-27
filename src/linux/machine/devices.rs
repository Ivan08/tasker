use super::{Disk, InterfaceInfo, Nic, Rates, Reader};
use crate::linux::{number, rate, read_trim};
use std::collections::HashMap;
use std::path::Path;

impl InterfaceInfo {
    fn read(path: &Path, up: bool) -> Self {
        Self {
            mac: read_trim(path.join("address")),
            wireless: path.join("wireless").is_dir(),
            physical: path.join("device").exists(),
            speed: number(path.join("speed")).filter(|v| *v > 0 && *v < u32::MAX as u64),
            up,
        }
    }
}

impl Reader {
    pub(super) fn disks(&mut self, stats: &str, dt: f64) -> Vec<Disk> {
        let mut out = Vec::new();
        let mut next = HashMap::new();
        for line in stats.lines() {
            let mut fields = line.split_ascii_whitespace();
            let Some(name) = fields.nth(2) else { continue };
            let Some(info) = self.topology.disks.get(name) else {
                continue;
            };
            let Some(v) = parse_counters::<11>(fields) else {
                continue;
            };
            let old = self.disk.get(name).unwrap_or(&v);
            let sectors = Rates::between([v[2], v[6]], [old[2], old[6]], dt);

            let (iops, latency_ms) = disk_io(&v, old, dt);
            let rates = Rates {
                input: sectors.input * 512.,
                output: sectors.output * 512.,
            };
            out.push(Disk {
                name: name.into(),
                model: info.model.clone(),
                capacity: info.capacity,
                kind: info.kind,
                rates,
                iops,
                latency_ms,
                temp: self.disk_temps.get(name).copied(),
                busy: (rate(v[9], old[9], dt) / 10.).min(100.),
                bytes: [v[2].saturating_mul(512), v[6].saturating_mul(512)],
                queue: v[8],
                physical: info.physical,
            });
            next.insert(name.to_owned(), v);
        }
        self.disk = next;
        out.sort_unstable_by(|a, b| b.physical.cmp(&a.physical).then(a.name.cmp(&b.name)));
        out
    }

    pub(super) fn network(&mut self, stats: &str, dt: f64) -> Vec<Nic> {
        let mut out = Vec::new();
        let mut next = HashMap::new();
        for line in stats.lines() {
            let Some((name, data)) = line.rsplit_once(':') else {
                continue;
            };
            let name = name.trim();
            let Some(v) = parse_counters::<16>(data.split_ascii_whitespace()) else {
                continue;
            };
            let bytes = [v[0], v[8]];
            let rates = Rates::between(bytes, *self.network.get(name).unwrap_or(&bytes), dt);

            out.push(self.interface(name, v, rates));
            next.insert(name.to_owned(), bytes);
        }
        self.network = next;
        out.sort_unstable_by(|a, b| {
            b.up.cmp(&a.up)
                .then(b.physical.cmp(&a.physical))
                .then(a.name.cmp(&b.name))
        });
        out
    }

    fn interface(&mut self, name: &str, v: [u64; 16], rates: Rates) -> Nic {
        let base = Path::new("/sys/class/net").join(name);
        let up = number(base.join("carrier")) == Some(1);
        // Refresh link metadata with the topology and on carrier changes.
        // Byte/packet counters and the link state remain live on every tick.
        let info = self
            .topology
            .interfaces
            .entry(name.into())
            .or_insert_with(|| InterfaceInfo::read(&base, up));
        if up != info.up {
            *info = InterfaceInfo::read(&base, up);
        }
        let bytes = [v[0], v[8]];
        Nic {
            name: name.into(),
            rates,
            bytes,
            packets: [v[1], v[9]],
            errors: [v[2], v[10]],
            dropped: [v[3], v[11]],
            speed: info.speed,
            up,
            wireless: info.wireless,
            mac: info.mac.clone(),
            physical: info.physical,
            addresses: self
                .topology
                .addresses
                .get(name)
                .cloned()
                .unwrap_or_default(),
        }
    }
}

fn disk_io(v: &[u64; 11], old: &[u64; 11], dt: f64) -> (Rates, f64) {
    let iops = Rates::between([v[0], v[4]], [old[0], old[4]], dt);
    let latency_ms = if iops.total() > 0. {
        (rate(v[3], old[3], dt) + rate(v[7], old[7], dt)) / iops.total()
    } else {
        0.
    };

    (iops, latency_ms)
}

fn parse_counters<'a, const N: usize>(
    mut fields: impl Iterator<Item = &'a str>,
) -> Option<[u64; N]> {
    let mut result = [0; N];
    for slot in &mut result {
        *slot = fields.next()?.parse().ok()?;
    }
    Some(result)
}

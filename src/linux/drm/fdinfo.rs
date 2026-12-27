//! Parse DRM client accounting without assuming a specific driver.
use std::collections::BTreeMap;
use std::io::Read;

#[derive(Clone, Hash, PartialEq, Eq)]
pub(super) struct Client {
    pub device: String,
    pub id: u64,
}

#[derive(Default, Debug)]
pub(super) struct Engine {
    ns: Option<u64>,
    cycles: Option<u64>,
    total: Option<u64>,
    capacity: u64,
}

fn bytes(value: &str) -> Option<u64> {
    let mut fields = value.split_ascii_whitespace();
    let n = fields.next()?.parse::<u64>().ok()?;
    n.checked_mul(match fields.next() {
        None | Some("B") => 1,
        Some("KiB") => 1024,
        Some("MiB") => 1 << 20,
        _ => return None,
    })
}

pub(super) struct Counters {
    pub client: Client,
    pub engines: BTreeMap<String, Engine>,
    pub memory: Option<u64>,
}

pub(super) fn read(pid: u32, fd: u32, buf: &mut [u8]) -> Option<Counters> {
    // A recycled descriptor may point at an unbounded epoll list.
    let mut file = std::fs::File::open(format!("/proc/{pid}/fdinfo/{fd}")).ok()?;
    let n = file.read(buf).ok()?;
    parse(std::str::from_utf8(&buf[..n]).ok()?)
}

fn parse(data: &str) -> Option<Counters> {
    let mut memory = BTreeMap::new();
    let mut device = None;
    let mut id = None;
    let mut engines = BTreeMap::<String, Engine>::new();
    for line in data.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if key == "drm-pdev" {
            device = Some(value.to_owned());
        } else if key == "drm-client-id" {
            id = value.parse().ok();
        } else if key.starts_with("drm-resident-") || key.starts_with("drm-memory-") {
            region(&mut memory, key, value);
        } else {
            engine(&mut engines, key, value);
        }
    }
    if engines.is_empty() && memory.is_empty() {
        return None;
    }
    // "drm-memory-" is a legacy alias. Count each region at most once.
    let memory =
        (!memory.is_empty()).then(|| memory.values().copied().fold(0u64, u64::saturating_add));
    Some(Counters {
        client: Client {
            device: device?,
            id: id?,
        },
        engines,
        memory,
    })
}

fn region<'a>(memory: &mut BTreeMap<&'a str, u64>, key: &'a str, value: &str) {
    // Prefer actual resident bytes regardless of order in fdinfo.
    let Some(n) = bytes(value) else { return };
    if let Some(name) = key.strip_prefix("drm-resident-") {
        memory.insert(name, n);
    } else if let Some(name) = key.strip_prefix("drm-memory-") {
        memory.entry(name).or_insert(n);
    }
}

fn engine(engines: &mut BTreeMap<String, Engine>, key: &str, value: &str) {
    if let Some(name) = key.strip_prefix("drm-cycles-") {
        engines.entry(name.into()).or_default().cycles = value.parse().ok();
    } else if let Some(name) = key.strip_prefix("drm-total-cycles-") {
        engines.entry(name.into()).or_default().total = value.parse().ok();
    } else if let Some(name) = key.strip_prefix("drm-engine-capacity-") {
        engines.entry(name.into()).or_default().capacity = value.parse().unwrap_or(1);
    } else if let Some(name) = key.strip_prefix("drm-engine-")
        && let Some(ns) = value.strip_suffix(" ns").and_then(|v| v.parse().ok())
    {
        engines.entry(name.into()).or_default().ns = Some(ns);
    }
}

impl Engine {
    pub fn load(&self, old: &Engine, elapsed: f64) -> Option<f64> {
        if elapsed <= 0. {
            return None;
        }
        let ratio = if let (Some(ns), Some(prev)) = (self.ns, old.ns) {
            ns.saturating_sub(prev) as f64 / (elapsed * 1e9)
        } else {
            let total = self.total?.checked_sub(old.total?)?;
            if total == 0 {
                return None;
            }
            self.cycles?.saturating_sub(old.cycles?) as f64 / total as f64
        };
        Some((100. * ratio / self.capacity.max(1) as f64).min(100.))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_engine_capacity_and_rejects_missing_time() {
        let text = "drm-pdev: 0000:01:00.0\ndrm-client-id: 7\ndrm-engine-capacity-video: 2\ndrm-engine-video: 1000000000 ns\ndrm-engine-copy: 8 ns";
        let Counters {
            client,
            engines: stats,
            ..
        } = parse(text).unwrap();
        assert_eq!(client.id, 7);
        let old = Engine {
            ns: Some(0),
            ..Default::default()
        };
        assert_eq!(stats["video"].load(&old, 2.), Some(25.));
        assert_eq!(old.load(&stats["video"], 2.), Some(0.));
        assert_eq!(old.load(&Engine::default(), 1.), None);
        assert!(parse("drm-driver: i915").is_none());
    }

    #[test]
    fn resident_regions_and_cycles() {
        let text = "drm-pdev: 0000:01:00.0\ndrm-client-id: 7\ndrm-resident-vram: 10 MiB\ndrm-memory-vram: 23 MiB\ndrm-resident-gtt: 1 KiB\ndrm-cycles-rcs: 350\ndrm-total-cycles-rcs: 1100";
        let data = parse(text).unwrap();
        assert_eq!(data.memory, Some(10 * 1024 * 1024 + 1024));
        let before = Engine {
            cycles: Some(100),
            total: Some(100),
            ..Default::default()
        };
        assert_eq!(data.engines["rcs"].load(&before, 1.), Some(25.));
        assert_eq!(bytes("13 MiBs"), None);
    }
}

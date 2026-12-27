//! Optional per-process GPU engine times from the DRM fdinfo ABI.
//! See https://docs.kernel.org/gpu/drm-usage-stats.html
use super::{Process, ProcessKey, System};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;

use std::time::Instant;

#[derive(Default)]
pub(super) struct Reader {
    last: Option<Instant>,
    counters: HashMap<Client, BTreeMap<String, Engine>>,
    redundant: HashMap<(ProcessKey, u32), (u32, Client)>,
    checked: Option<Instant>,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct Client {
    device: String,
    id: u64,
}

#[derive(Default, Debug)]
struct Engine {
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

struct Counters {
    client: Client,
    engines: BTreeMap<String, Engine>,
    memory: Option<u64>,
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
        } else if let Some(region) = key
            .strip_prefix("drm-resident-")
            .or_else(|| key.strip_prefix("drm-memory-"))
        {
            if let Some(n) = bytes(value) {
                // Some drivers expose both counters. Prefer the actual
                // resident bytes regardless of order in fdinfo.
                if key.starts_with("drm-resident-") {
                    memory.insert(region, n);
                } else {
                    memory.entry(region).or_insert(n);
                }
            }
        } else if let Some(name) = key.strip_prefix("drm-cycles-") {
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

impl Engine {
    fn load(&self, old: &Engine, elapsed: f64) -> Option<f64> {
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
impl Reader {
    pub fn read(
        &mut self,
        now: Instant,
        tasks: &[Process],
        s: &mut System,
        files: &[(ProcessKey, u32)],
    ) {
        let dt = self
            .last
            .map_or(0., |t| now.duration_since(t).as_secs_f64());
        let mut next = HashMap::with_capacity(self.counters.len());
        let mut owners = HashMap::<Client, (HashSet<ProcessKey>, Option<u64>)>::new();
        // Duplicated and inherited file descriptors may share one client.
        let mut info = [0; 16 * 1024];
        if self
            .checked
            .is_none_or(|t| now.duration_since(t).as_secs() >= 8)
        {
            self.redundant.clear();
            self.checked = Some(now);
        }
        let mut seen = HashMap::<(ProcessKey, Client), u32>::new();
        for &(key, fd) in files {
            if !tasks.is_empty() && tasks.binary_search_by_key(&key, |p| p.key).is_err() {
                continue;
            }
            // Only skip aliases in the SAME process, and only if the
            // original descriptor still reports the expected client.
            if let Some((original, client)) = self.redundant.get(&(key, fd))
                && seen.get(&(key, client.clone())) == Some(original)
            {
                continue;
            }
            // A recycled descriptor may point at an unbounded epoll list.
            let Ok(mut file) = std::fs::File::open(format!("/proc/{}/fdinfo/{fd}", key.pid)) else {
                continue;
            };
            let Ok(n) = file.read(&mut info) else {
                continue;
            };
            let Some(Counters {
                client,
                engines,
                memory,
            }) = std::str::from_utf8(&info[..n]).ok().and_then(parse)
            else {
                continue;
            };
            if let Some(&first) = seen.get(&(key, client.clone())) {
                self.redundant.insert((key, fd), (first, client));
                continue;
            }
            seen.insert((key, client.clone()), fd);
            owners
                .entry(client.clone())
                .or_insert_with(|| (HashSet::new(), memory))
                .0
                .insert(key);
            next.entry(client).or_insert(engines);
        }
        let mut totals = HashMap::<(&str, &str), f64>::new();
        let mut by_task = HashMap::<(ProcessKey, &str, &str), f64>::new();
        for (client, times) in &next {
            let (owners, memory) = &owners[client];
            let Some(g) = s
                .gpus
                .iter_mut()
                .find(|g| g.pci == client.device && g.driver != "nvidia")
            else {
                continue;
            };
            if owners.len() == 1
                && let Some(&i) = owners.iter().next()
                && let Some(n) = memory
            {
                let info = g.clients.entry(i.pid).or_default();
                info.memory = Some(info.memory.unwrap_or_default().saturating_add(*n));
            }
            let Some(old) = self.counters.get(client) else {
                continue;
            };
            for (name, engine) in times {
                let Some(v) = old.get(name).and_then(|last| engine.load(last, dt)) else {
                    continue;
                };
                *totals.entry((&client.device, name)).or_default() += v;
                if owners.len() == 1
                    && let Some(&i) = owners.iter().next()
                {
                    *by_task.entry((i, &client.device, name)).or_default() += v;
                }
            }
        }
        for ((i, id, _), v) in by_task {
            if let Some(g) = s.gpus.iter_mut().find(|g| g.pci == id) {
                let info = g.clients.entry(i.pid).or_default();
                info.busy = Some(info.busy.unwrap_or(0.).max(v.min(100.)));
            }
        }
        for gpu in &mut s.gpus {
            if gpu.driver == "nvidia" {
                continue;
            }
            gpu.engines = totals
                .iter()
                .filter(|((id, _), _)| *id == gpu.pci)
                .map(|((_, name), v)| (name.to_string(), v.min(100.)))
                .collect();
            gpu.engines.sort_by(|a, b| a.0.cmp(&b.0));
        }
        self.counters = next;
        self.last = Some(now);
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

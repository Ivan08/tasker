//! Optional per-process GPU engine times from the DRM fdinfo ABI.
//! See https://docs.kernel.org/gpu/drm-usage-stats.html
use super::{Process, ProcessKey, System};
use std::collections::{BTreeMap, HashMap, HashSet};

mod fdinfo;
use fdinfo::{Client, Counters, Engine};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Reader {
    last: Option<Instant>,
    counters: HashMap<Client, BTreeMap<String, Engine>>,
    redundant: HashMap<(ProcessKey, u32), (u32, Client)>,
    checked: Option<Instant>,
}

struct Owners {
    keys: HashSet<ProcessKey>,
    memory: Option<u64>,
}

impl Owners {
    fn unique(&self) -> Option<ProcessKey> {
        if self.keys.len() == 1 {
            self.keys.iter().next().copied()
        } else {
            None
        }
    }
}

struct Sample {
    counters: HashMap<Client, BTreeMap<String, Engine>>,
    owners: HashMap<Client, Owners>,
}

#[derive(Default)]
struct Usage<'a> {
    totals: HashMap<(&'a str, &'a str), f64>,
    by_task: HashMap<(ProcessKey, &'a str, &'a str), f64>,
}

impl Sample {
    fn add(
        &mut self,
        key: ProcessKey,
        client: Client,
        memory: Option<u64>,
        engines: BTreeMap<String, Engine>,
    ) {
        self.owners
            .entry(client.clone())
            .or_insert_with(|| Owners {
                memory,
                keys: HashSet::new(),
            })
            .keys
            .insert(key);
        self.counters.entry(client).or_insert(engines);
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

        let sample = self.collect(now, tasks, files);
        self.account(&sample, dt, s);
        self.counters = sample.counters;
        self.last = Some(now);
    }

    fn expire_aliases(&mut self, now: Instant) {
        if self
            .checked
            .is_none_or(|t| now.duration_since(t).as_secs() >= 8)
        {
            self.redundant.clear();
            self.checked = Some(now);
        }
    }

    fn collect(&mut self, now: Instant, tasks: &[Process], files: &[(ProcessKey, u32)]) -> Sample {
        let mut sample = Sample {
            counters: HashMap::with_capacity(self.counters.len()),
            owners: HashMap::new(),
        };
        // Duplicated and inherited file descriptors may share one client.
        let mut info = [0; 16 * 1024];
        self.expire_aliases(now);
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

            let Some(Counters {
                client,
                engines,
                memory,
            }) = fdinfo::read(key.pid, fd, &mut info)
            else {
                continue;
            };
            if let Some(&first) = seen.get(&(key, client.clone())) {
                self.redundant.insert((key, fd), (first, client));
                continue;
            }
            seen.insert((key, client.clone()), fd);

            sample.add(key, client, memory, engines);
        }
        sample
    }

    fn account(&self, sample: &Sample, dt: f64, s: &mut System) {
        let mut usage = Usage::default();
        for (client, times) in &sample.counters {
            let owners = &sample.owners[client];
            let Some(g) = s
                .gpus
                .iter_mut()
                .find(|g| g.pci == client.device && g.driver != "nvidia")
            else {
                continue;
            };

            let owner = owners.unique();
            if let (Some(key), Some(n)) = (owner, owners.memory) {
                let info = g.clients.entry(key.pid).or_default();
                info.memory = Some(info.memory.unwrap_or_default().saturating_add(n));
            }
            let Some(old) = self.counters.get(client) else {
                continue;
            };
            for (name, engine) in times {
                let Some(v) = old.get(name).and_then(|last| engine.load(last, dt)) else {
                    continue;
                };

                *usage.totals.entry((&client.device, name)).or_default() += v;
                if let Some(key) = owner {
                    *usage
                        .by_task
                        .entry((key, &client.device, name))
                        .or_default() += v;
                }
            }
        }
        usage.assign(s);
    }
}

impl Usage<'_> {
    fn assign(self, s: &mut System) {
        for ((i, id, _), v) in self.by_task {
            if let Some(g) = s.gpus.iter_mut().find(|g| g.pci == id) {
                let info = g.clients.entry(i.pid).or_default();
                info.busy = Some(info.busy.unwrap_or(0.).max(v.min(100.)));
            }
        }
        for gpu in &mut s.gpus {
            if gpu.driver == "nvidia" {
                continue;
            }
            gpu.engines = self
                .totals
                .iter()
                .filter(|((id, _), _)| *id == gpu.pci)
                .map(|((_, name), v)| (name.to_string(), v.min(100.)))
                .collect();
            gpu.engines.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }
}

//! Direct, read-only kernel sampling. Mutating operations live in actions.
mod drm;
mod gpu;
mod handles;
mod machine;
mod nvidia;
pub use gpu::{Gpu, GpuUsage};
mod process;
mod smart;
mod sockets;
pub use smart::{Smart, read_smart};
pub mod actions;

use std::fs;
use std::io;
use std::time::Instant;

pub use machine::{Battery, CoreKind, Cpu, Device, Disk, Host, Memory, Nic, System};
pub use process::{Identity, Inspect, Process, ProcessKey, Resources, State, inspect};
pub use sockets::{Connection, Protocol, SocketId, SocketState};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Processes,
    Performance,
    Connections,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rates {
    pub input: f64,
    pub output: f64,
}

impl Rates {
    pub fn total(self) -> f64 {
        self.input + self.output
    }
    fn between(current: [u64; 2], previous: [u64; 2], dt: f64) -> Self {
        Self {
            input: rate(current[0], previous[0], dt),
            output: rate(current[1], previous[1], dt),
        }
    }
}

impl std::ops::AddAssign for Rates {
    fn add_assign(&mut self, rhs: Self) {
        self.input += rhs.input;
        self.output += rhs.output;
    }
}

fn rate(value: u64, old: u64, dt: f64) -> f64 {
    if dt > 0.0 {
        value.saturating_sub(old) as f64 / dt
    } else {
        0.0
    }
}

fn read_trim(path: impl AsRef<std::path::Path>) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn number(path: impl AsRef<std::path::Path>) -> Option<u64> {
    // These are single numeric sysfs attributes. Read them in one syscall
    // without allocating a page based on the virtual file's st_size.
    use std::io::Read;
    let mut buf = [0; 64];
    let len = fs::File::open(path).ok()?.read(&mut buf).ok()?;
    std::str::from_utf8(&buf[..len]).ok()?.trim().parse().ok()
}

fn entries(path: impl AsRef<std::path::Path>) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(path).into_iter().flatten().flatten()
}

pub fn current_uid() -> u32 {
    // SAFETY: geteuid has no arguments.
    unsafe { libc::geteuid() }
}

pub struct Snapshot {
    pub at: Instant,
    pub system: System,
    pub processes: Vec<Process>,
    pub connections: Vec<Connection>,
    pub warning: Option<String>,
    pub page: Page,
}

impl Snapshot {
    pub fn process(&self, key: ProcessKey) -> Option<&Process> {
        self.by_pid(key.pid).filter(|p| p.key == key)
    }
    pub fn by_pid(&self, pid: u32) -> Option<&Process> {
        self.processes
            .binary_search_by_key(&pid, |p| p.key.pid)
            .ok()
            .map(|idx| &self.processes[idx])
    }
}

/// The UI requests expensive per-client stats independently of device totals.
#[derive(Clone, Copy, Debug)]
pub struct SamplePlan {
    pub page: Page,
    pub tcp: bool,
    pub gpu: bool,
    pub drm: bool,
    pub clients: bool,
    pub selected: Option<ProcessKey>,
    pub history_only: bool,
}

/// Keep the deltas in the sampler so dropping a frame never corrupts rates.
#[derive(Default)]
pub struct Sampler {
    machine: machine::Reader,
    tasks: process::Reader,
    sockets: sockets::Reader,
    handles: handles::Handles,
    gpu: gpu::Reader,
    drm: drm::Reader,
    counts: Option<(Instant, usize)>,
    drm_at: Option<Instant>,
}

impl Sampler {
    /// Release driver polling requests during explicit pause.
    pub fn suspend(&mut self) {
        self.gpu = gpu::Reader::default();
        self.drm_at = None;
        self.tasks.reset();
        self.sockets.clear();
        self.handles = handles::Handles::default();
        self.drm = drm::Reader::default();
    }

    pub fn sample(&mut self, page: Page, per_process_net: bool) -> io::Result<Snapshot> {
        self.sample_with_gpu(page, per_process_net, false)
    }

    pub fn sample_with_gpu(
        &mut self,
        page: Page,
        per_process_net: bool,
        drm: bool,
    ) -> io::Result<Snapshot> {
        self.sample_plan(SamplePlan {
            page,
            tcp: per_process_net,
            gpu: drm,
            drm,
            clients: drm,
            selected: None,
            history_only: false,
        })
    }

    pub fn sample_plan(&mut self, plan: SamplePlan) -> io::Result<Snapshot> {
        self.collect(plan, false)
    }

    /// Hand off a complete live frame before refreshing the slow sensor
    /// caches. The same worker performs both steps, with no second queue.
    pub fn sample_live<T>(
        &mut self,
        plan: SamplePlan,
        publish: impl FnOnce(io::Result<Snapshot>) -> T,
    ) -> T {
        let result = publish(self.collect(plan, true));
        self.machine.refresh_slow_sensors();
        result
    }

    fn collect(&mut self, plan: SamplePlan, defer_slow: bool) -> io::Result<Snapshot> {
        let SamplePlan {
            page,
            tcp,
            gpu,
            drm,
            clients,
            selected,
            history_only,
        } = plan;
        let at = Instant::now();
        let (mut system, elapsed_ticks) =
            self.machine
                .read(at, page == Page::Performance, defer_slow)?;
        system.gpus = self
            .gpu
            .read(at, gpu && (!history_only || selected.is_some()));
        let all_sockets = page == Page::Connections && !history_only;
        let global_tcp = all_sockets || (page == Page::Processes && tcp && !history_only);
        let selected = selected.filter(|_| page == Page::Processes);
        let foreground_drm = drm && (!history_only || selected.is_some());
        // Hidden per-engine charts only need occasional real samples. Use
        // their actual time deltas and never copy the last value forward.
        let bootstrap = self.drm_at.is_none() && !history_only && page == Page::Performance;
        let periodic = !self.handles.drm.is_empty()
            && self
                .drm_at
                .is_none_or(|t| at.duration_since(t).as_secs() >= 3);
        let need_drm = (foreground_drm || periodic || bootstrap)
            && system
                .gpus
                .iter()
                .any(|g| g.driver != "nvidia" && !g.sleeping);
        let need_tasks =
            !history_only && (page != Page::Performance || clients) || selected.is_some();
        // Seed engine histories even when the first tab is the CPU. Rediscover
        // clients on GPU demand, and reuse the inventory on the other tabs.
        let target = selected.filter(|_| history_only);
        let inventory =
            !history_only && (foreground_drm || bootstrap) && need_drm && self.handles.due(at);
        let mut processes = if need_tasks || inventory {
            self.tasks.read(
                at,
                elapsed_ticks,
                page == Page::Processes && need_tasks,
                target,
            )?
        } else {
            self.tasks.reset();
            Vec::new()
        };
        if target.is_none() && !processes.is_empty() {
            system.threads = processes.iter().map(|p| u64::from(p.threads)).sum();
            system.processes = processes.len();
            self.counts = Some((at, system.processes));
        } else if !history_only {
            if let Some((_, count)) = self
                .counts
                .filter(|(last, _)| at.duration_since(*last).as_secs() < 5)
            {
                system.processes = count;
            } else {
                system.processes = entries("/proc")
                    .filter(|e| {
                        e.file_name()
                            .as_encoded_bytes()
                            .first()
                            .is_some_and(u8::is_ascii_digit)
                    })
                    .count();
                self.counts = Some((at, system.processes));
            }
        }
        if let Some(key) = target {
            self.handles.update_one(at, key, processes.first());
        } else if need_tasks && (global_tcp || selected.is_some() || need_drm) || inventory {
            self.handles.update(at, &processes, global_tcp, selected);
        }
        if need_drm {
            let inventory = if target.is_some() {
                &[][..]
            } else {
                processes.as_slice()
            };
            self.drm.read(at, inventory, &mut system, &self.handles.drm);
            self.drm_at = Some(at);
        }
        if gpu && need_tasks {
            gpu::assign(&system.gpus, &mut processes);
        }
        let mut warning = None;
        let ids = selected.and_then(|key| self.handles.inodes(key).map(|ids| (key, ids)));
        let monitored = ids.is_some();
        let result = if global_tcp {
            self.sockets.read(at, all_sockets)
        } else if let Some((key, ids)) = ids {
            self.sockets.selected(at, key, ids)
        } else {
            self.sockets.clear();
            Ok(Vec::new())
        };
        let mut connections = match result {
            Ok(items) => items,
            Err(err) => {
                warning = Some(format!("Нет данных о сокетах · {err}"));
                Vec::new()
            }
        };
        self.handles.resolve(at, &mut processes, &mut connections);
        if monitored
            && warning.is_none()
            && let Some(key) = selected
            && let Ok(i) = processes.binary_search_by_key(&key, |p| p.key)
            && processes[i].sockets == 0
        {
            processes[i].usage.tcp = Some(Rates::default());
        }
        if !need_tasks {
            processes.clear()
        }
        Ok(Snapshot {
            at,
            system,
            processes,
            connections,
            warning,
            page,
        })
    }
}

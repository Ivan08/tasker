use super::snapshot::DrmWork;
use super::*;
use std::io;
use std::time::Instant;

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

    fn collect(&mut self, mut plan: SamplePlan, defer_slow: bool) -> io::Result<Snapshot> {
        let at = Instant::now();
        let (mut system, ticks) =
            self.machine
                .read(at, plan.page == Page::Performance, defer_slow)?;
        system.gpus = self.gpu.read(
            at,
            plan.gpu && (!plan.history_only || plan.selected.is_some()),
        );
        plan.selected = plan.selected.filter(|_| plan.page == Page::Processes);
        let work = plan.drm_work(at, self.drm_at, &self.handles, &system.gpus);
        let processes = self.processes(at, ticks, plan, work.discover)?;
        self.update_counts(at, plan, &mut system, &processes);
        self.update_handles(at, plan, &work, &processes);
        let mut frame = Snapshot {
            at,
            system,
            processes,
            connections: Vec::new(),
            warning: None,
            page: plan.page,
        };
        self.graphics(&mut frame, plan, work);
        self.connections(&mut frame, plan);
        if !plan.needs_tasks() {
            frame.processes.clear();
        }
        Ok(frame)
    }

    fn processes(
        &mut self,
        at: Instant,
        ticks: u64,
        plan: SamplePlan,
        discover: bool,
    ) -> io::Result<Vec<Process>> {
        if !plan.needs_tasks() && !discover {
            self.tasks.reset();
            return Ok(Vec::new());
        }
        let io = plan.page == Page::Processes && plan.needs_tasks();
        self.tasks.read(at, ticks, io, plan.target())
    }

    fn update_counts(
        &mut self,
        at: Instant,
        plan: SamplePlan,
        system: &mut System,
        processes: &[Process],
    ) {
        if plan.target().is_none() && !processes.is_empty() {
            system.threads = processes.iter().map(|p| u64::from(p.threads)).sum();
            system.processes = processes.len();
            self.counts = Some((at, system.processes));
        } else if !plan.history_only {
            system.processes = self.process_count(at);
        }
    }

    fn process_count(&mut self, at: Instant) -> usize {
        if let Some((_, count)) = self
            .counts
            .filter(|(last, _)| at.duration_since(*last).as_secs() < 5)
        {
            return count;
        }
        let count = entries("/proc")
            .filter(|e| {
                e.file_name()
                    .as_encoded_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_digit)
            })
            .count();
        self.counts = Some((at, count));
        count
    }

    fn update_handles(
        &mut self,
        at: Instant,
        plan: SamplePlan,
        work: &DrmWork,
        processes: &[Process],
    ) {
        if let Some(key) = plan.target() {
            self.handles.update_one(at, key, processes.first());
        } else if work.discover
            || plan.needs_tasks() && (plan.global_tcp() || plan.selected.is_some() || work.sample)
        {
            self.handles
                .update(at, processes, plan.global_tcp(), plan.selected);
        }
    }

    fn graphics(&mut self, frame: &mut Snapshot, plan: SamplePlan, work: DrmWork) {
        if work.sample {
            let inventory = if plan.target().is_some() {
                &[][..]
            } else {
                frame.processes.as_slice()
            };
            self.drm
                .read(frame.at, inventory, &mut frame.system, &self.handles.drm);
            self.drm_at = Some(frame.at);
        }
        if plan.gpu && plan.needs_tasks() {
            gpu::assign(&frame.system.gpus, &mut frame.processes);
        }
    }

    fn connections(&mut self, frame: &mut Snapshot, plan: SamplePlan) {
        let ids = plan
            .selected
            .and_then(|key| self.handles.inodes(key).map(|ids| (key, ids)));
        let monitored = ids.is_some();
        let result = if plan.global_tcp() {
            self.sockets.read(frame.at, plan.all_sockets())
        } else if let Some((key, ids)) = ids {
            self.sockets.selected(frame.at, key, ids)
        } else {
            self.sockets.clear();
            Ok(Vec::new())
        };
        match result {
            Ok(items) => frame.connections = items,
            Err(err) => {
                frame.warning = Some(crate::local_format!(
                    "Нет данных о сокетах · {err}",
                    "No socket data · {err}"
                ))
            }
        }
        self.handles
            .resolve(frame.at, &mut frame.processes, &mut frame.connections);
        if monitored
            && frame.warning.is_none()
            && let Some(key) = plan.selected
            && let Ok(i) = frame.processes.binary_search_by_key(&key, |p| p.key)
            && frame.processes[i].sockets == 0
        {
            frame.processes[i].usage.tcp = Some(Rates::default());
        }
    }
}

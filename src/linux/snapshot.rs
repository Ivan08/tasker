use super::{Connection, Gpu, Page, Process, ProcessKey, System, handles::Handles};
use std::time::Instant;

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

impl SamplePlan {
    pub(super) fn all_sockets(self) -> bool {
        self.page == Page::Connections && !self.history_only
    }
    pub(super) fn global_tcp(self) -> bool {
        self.all_sockets() || (self.page == Page::Processes && self.tcp && !self.history_only)
    }
    pub(super) fn needs_tasks(self) -> bool {
        !self.history_only
            && (matches!(self.page, Page::Processes | Page::Connections) || self.clients)
            || self.selected.is_some()
    }
    pub(super) fn target(self) -> Option<ProcessKey> {
        self.selected.filter(|_| self.history_only)
    }
}

/// A full process inventory is only needed to discover new DRM clients.
pub(super) struct DrmWork {
    pub sample: bool,
    pub discover: bool,
}

impl SamplePlan {
    fn foreground_drm(self) -> bool {
        self.drm && (!self.history_only || self.selected.is_some())
    }

    pub(super) fn drm_work(
        self,
        at: Instant,
        last: Option<Instant>,
        handles: &Handles,
        gpus: &[Gpu],
    ) -> DrmWork {
        // Seed engine histories even when the first tab is the CPU.
        let bootstrap = last.is_none() && !self.history_only && self.page == Page::Performance;
        let foreground = self.foreground_drm();
        let periodic = periodic_drm(at, last, handles);
        let sample = (foreground || bootstrap || periodic) && has_active_drm(gpus);
        let discover = sample && !self.history_only && (foreground || bootstrap) && handles.due(at);
        DrmWork { sample, discover }
    }
}

// Hidden engine charts use occasional real samples with their actual deltas.
fn periodic_drm(at: Instant, last: Option<Instant>, handles: &Handles) -> bool {
    !handles.drm.is_empty() && last.is_none_or(|t| at.duration_since(t).as_secs() >= 3)
}

fn has_active_drm(gpus: &[Gpu]) -> bool {
    gpus.iter().any(|g| g.driver != "nvidia" && !g.sleeping)
}

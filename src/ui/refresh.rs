use super::*;

impl App {
    pub fn want_gpu(&self) -> bool {
        (self.page == Page::Performance
            && (self.views.all_charts || matches!(self.history.selected, Device::Gpu(_))))
            || (self.page == Page::Processes
                && (self.tracked_process().is_some()
                    || self
                        .tasks
                        .columns
                        .iter()
                        .any(|c| matches!(c, Column::Gpu | Column::GpuMemory))))
    }
    pub fn tracked_process(&self) -> Option<ProcessKey> {
        if let Some(Dialog::Inspect(dialog)) = &self.dialog {
            return self.snap.process(dialog.key).map(|p| p.key);
        }
        self.single_key().filter(|_| {
            self.page == Page::Processes
                && if self.size.w >= 1002 {
                    self.views.details
                } else {
                    self.views.drawer
                }
        })
    }
    pub fn plan(&self, history_only: bool) -> linux::SamplePlan {
        linux::SamplePlan {
            page: self.page,
            tcp: self.tasks.columns.contains(&Column::Tcp),
            gpu: self.want_gpu(),
            drm: self.want_gpu()
                && (self.page != Page::Performance
                    || self.views.all_charts
                    || matches!(&self.history.selected, Device::Gpu(id) if self.snap.system.gpus.iter()
                    .any(|g|g.name==*id && g.driver!="nvidia"))),
            clients: self.page == Page::Performance
                && !self.views.all_charts
                && matches!(self.history.selected, Device::Gpu(_))
                && self.views.gpu_view == GpuView::Processes,
            selected: self.tracked_process(),
            history_only,
        }
    }
    pub fn record_background(&mut self, snap: &Snapshot) {
        if let Some(Dialog::Inspect(dialog)) = &mut self.dialog {
            dialog.record(snap);
        }
        self.history.record(snap);
    }
    pub fn accept(&mut self, snap: Snapshot) {
        if self.page != snap.page {
            return;
        }
        if self.history.latest.is_none() && snap.system.gpus.is_empty() {
            self.tasks
                .columns
                .retain(|c| !matches!(c, Column::Gpu | Column::GpuMemory));
            self.tasks.columns.insert(2, Column::User);
        }
        let freeze = self.ready && self.snap.page == snap.page && self.hold_rows();
        let previous = std::mem::replace(&mut self.snap, snap);
        self.ready = true;
        self.refresh_rows(freeze.then_some(&previous));
        if let Some(key) = self.pending_jump.take() {
            self.jump(key);
        }
        if let Some(Dialog::Inspect(dialog)) = &mut self.dialog {
            dialog.record(&self.snap);
        }
        self.history.record(&self.snap);
        self.dirty = true;
    }
    pub fn sample_failed(&mut self, message: String) {
        self.snap.warning = Some(message);
        self.dirty = true;
    }
}

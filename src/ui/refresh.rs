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
        let selected = self.tracked_process();
        let tcp = self.tasks.columns.contains(&Column::Tcp);
        // A global TCP column needs consecutive full socket inventories.
        let focused = selected.is_some() && !tcp && self.can_focus(Instant::now());
        linux::SamplePlan {
            page: self.page,
            tcp,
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
            selected,
            history_only: history_only || focused,
        }
    }
    fn can_focus(&self, now: Instant) -> bool {
        // Keep a periodic complete snapshot for the dimmed table and
        // per-process history. Explicit refreshes always fetch every row.
        self.page == Page::Processes
            && matches!(self.dialog, Some(Dialog::Inspect(_)))
            && !self.refresh
            && !self.paused
            && now.saturating_duration_since(self.snap.at) < Duration::from_millis(3500)
    }

    pub fn record_focused(&mut self, snap: &Snapshot, selected: Option<ProcessKey>) {
        self.record_background(snap);
        if let Some(Dialog::Inspect(dialog)) = &self.dialog
            && Some(dialog.key) == selected
        {
            if snap.process(dialog.key).is_none() {
                // Confirm exit or PID reuse against the next full table.
                self.refresh = true;
            } else if dialog.tab == ProcessTab::Load {
                if self.notice.is_some() || self.menu.is_some() || self.input.tooltip {
                    self.dirty = true;
                } else {
                    self.load_dirty = true;
                }
            }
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
        if self.history.latest.is_none()
            && snap.system.gpus.is_empty()
            && !self.is_mini()
            && !self.views.prefs.saved_columns
        {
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

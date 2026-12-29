use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn select_task(&mut self, idx: usize, mods: Mods) {
        self.tasks
            .select(idx, &self.snap.processes, mods.ctrl, mods.shift);
        let selected = self.single_key();
        let changed = self.history.process != selected;
        self.history.set_process(selected);
        if selected.is_some() && !mods.shift && !mods.ctrl {
            if self.size.w >= 1002 {
                self.views.details = true
            } else {
                self.views.drawer = true
            }
            self.history.record_process(&self.snap);
            if changed && !self.paused {
                self.refresh = true;
            }
        }
        self.scroll.remove(&Scroll::Details);
        self.dirty = true;
    }
    pub(super) fn select_socket(&mut self, idx: usize) {
        if let Some(row) = self.net.rows.get(idx) {
            self.net.focused_group = row.group.clone();
            self.net.selected = row
                .group
                .is_none()
                .then_some(self.snap.connections[row.index].id);
            self.dirty = true;
        }
    }
    pub(super) fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.views.services.reload = true;
            self.ready = false;
            self.frozen = false;
            if page != Page::Processes {
                self.pending_jump = None;
            }
            self.tasks.rows.clear();
            self.net.rows.clear();
            self.refresh = true;
            self.menu = None;
            self.input.last_click = None;
            self.searching = false;
            self.search_all = false;
            self.caret = self.query().len();
            self.dirty = true;
        }
    }
    pub(in crate::ui) fn jump(&mut self, key: ProcessKey) {
        if self.page != Page::Processes {
            self.pending_jump = Some(key);
            self.go(Page::Processes);
            return;
        }
        let Some(target) = self.snap.process(key) else {
            self.notice(tr("Процесс уже завершён"), true);
            return;
        };
        if target.identity.kernel {
            self.tasks.hide_kernel = false;
        }
        self.tasks.query.clear();
        self.caret = 0;
        self.tasks.mine = false;
        self.tasks.set_view(View::List);
        self.rebuild();
        if let Some(index) = self.tasks.row_for(key, &self.snap.processes) {
            self.select_task(index, Mods::default());
            self.scroll
                .insert(Scroll::Tasks, ((index as i32 - 3) * ROW).max(0));
            if self.size.w >= 1002 {
                self.views.details = true;
            } else {
                self.views.drawer = true;
            }
        }
    }

    pub(super) fn reveal(&mut self, id: Scroll, i: usize) {
        let Some(range) = self.ranges.get(&id) else {
            return;
        };
        let target = i as i32 * range.step;
        let prev = self.offset(id);
        let end = prev + (range.view / range.step - 1) * range.step;
        let pos = if target < prev {
            target
        } else if target > end {
            prev + target - end
        } else {
            prev
        };
        self.scroll.insert(id, pos.clamp(0, range.max));
    }

    pub(super) fn select_device(&mut self, dev: Device) {
        if self.views.all_charts {
            self.views.all_charts = false;
            self.views.gpu_view = GpuView::Overview;
            self.views.cpu_view = CpuView::Overview;
        }
        if self.page != Page::Performance {
            self.perf_query.clear();
            self.views.gpu_view = GpuView::Overview;
        }
        self.history.set_device(dev);
        self.go(Page::Performance);
        if self.want_gpu() {
            self.refresh = true;
        }
        self.scroll.remove(&Scroll::Performance);
        if let Some(i) = self
            .devices()
            .iter()
            .position(|(k, _)| *k == self.history.selected)
        {
            self.reveal(Scroll::Devices, i);
        }
    }
}

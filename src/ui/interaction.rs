use super::*;

impl App {
    pub(super) fn hold_rows(&self) -> bool {
        if matches!(self.page, Page::Performance | Page::Services) {
            return false;
        }
        if self.dialog.is_some() || self.menu.is_some() {
            return true;
        }
        if !self.views.pause_sort {
            return false;
        }
        self.hovered()
            .and_then(|i| self.hits.get(i))
            .is_some_and(|h| {
                matches!(
                    h.cmd,
                    Cmd::Task(TaskOp::Row(_))
                        | Cmd::Task(TaskOp::Expand(_))
                        | Cmd::Socket(SocketOp::SocketGroup(_))
                        | Cmd::Socket(SocketOp::Connection(_))
                )
            })
    }
    pub(super) fn rebuild(&mut self) {
        self.refresh_rows(None);
    }
    pub(super) fn refresh_rows(&mut self, old: Option<&Snapshot>) {
        if self.snap.page != self.page {
            return;
        }
        self.frozen = old.is_some();
        match self.page {
            Page::Processes => self
                .tasks
                .update(&self.snap.processes, old.map(|s| s.processes.as_slice())),
            Page::Connections => self.net.update(&self.snap, old),
            Page::Services => {}
            Page::Performance => {
                let d = self.snap.system.devices();
                if !d.contains(&self.history.selected) {
                    self.history.set_device(Device::Cpu);
                }
            }
        }
        self.sync_history_target();
        self.dirty = true;
    }
    pub(super) fn sync_history_target(&mut self) {
        let key = match &self.dialog {
            Some(Dialog::Inspect(dialog)) => Some(dialog.key),
            _ => self.single_key(),
        };
        self.history.set_process(key);
    }
    pub(super) fn single_key(&self) -> Option<ProcessKey> {
        (self.tasks.selected.len() == 1)
            .then(|| self.tasks.selected.iter().next().copied())
            .flatten()
    }
    pub(super) fn query(&self) -> &str {
        match self.page {
            Page::Services => &self.views.services.query,
            Page::Processes => &self.tasks.query,
            Page::Performance => &self.perf_query,
            Page::Connections => &self.net.query,
        }
    }
    pub(super) fn query_mut(&mut self) -> &mut String {
        match self.page {
            Page::Services => &mut self.views.services.query,
            Page::Processes => &mut self.tasks.query,
            Page::Performance => &mut self.perf_query,
            Page::Connections => &mut self.net.query,
        }
    }
    pub(super) fn offset(&self, id: Scroll) -> i32 {
        self.scroll.get(&id).copied().unwrap_or_default()
    }
    pub(super) fn scroll_range(
        &mut self,
        id: Scroll,
        region: Rect,
        content: i32,
        step: i32,
    ) -> i32 {
        let max = (content - region.h).max(0);
        let y = self.offset(id).clamp(0, max);
        self.scroll.insert(id, y);
        self.ranges.insert(
            id,
            Range {
                region,
                view: region.h,
                max,
                step,
            },
        );
        y
    }
    pub(super) fn scrollbar(&mut self, c: &mut Canvas, id: Scroll) {
        let Some(range) = self.ranges.get(&id).copied() else {
            return;
        };
        if range.max == 0 || range.view < 32 {
            return;
        }
        let r = range.region;
        let (height, top) = self.thumb(id, range);
        let track = rect(r.right() - 10, r.y, 10, r.h);
        let hot = self.hit(track, Cmd::Scrollbar(id), "")
            || self.input.dragging.is_some_and(|(key, _, _)| key == id);
        let thumb = rect(
            track.x + if hot { 1 } else { 3 },
            top,
            if hot { 7 } else { 4 },
            height,
        );
        c.round(
            thumb,
            3,
            if hot {
                c.t.muted
            } else {
                mix(c.t.muted, c.t.surface, 0.55)
            },
        );
    }
    pub(super) fn thumb(&self, id: Scroll, range: Range) -> (i32, i32) {
        let h =
            ((range.view as f64).powi(2) / (range.view + range.max).max(1) as f64).round() as i32;
        let height = h.max(26).min(range.view);
        let y = (self.offset(id) as f64 * (range.view - height) as f64 / range.max.max(1) as f64)
            .round() as i32;
        (height, range.region.y + y)
    }
    pub(super) fn hit(&mut self, r: Rect, cmd: Cmd, tip: impl Into<String>) -> bool {
        self.hits.push(Hit {
            rect: r,
            cmd,
            tip: tip.into(),
        });
        r.contains(self.input.pointer)
    }
    pub(super) fn hovered(&self) -> Option<usize> {
        self.hits
            .iter()
            .rposition(|h| h.rect.contains(self.input.pointer))
    }
}

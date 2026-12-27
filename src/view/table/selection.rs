use super::*;

impl TaskTable {
    pub fn set_view(&mut self, view: View) {
        self.view = view;
        self.clear();
    }
    pub fn clear(&mut self) {
        self.anchor = None;
        self.focus = None;
        self.selected.clear();
    }
    pub fn focused(&self, tasks: &[Process]) -> Option<usize> {
        let (key, group) = self.focus?;
        self.rows
            .iter()
            .position(|r| tasks[r.index].key == key && r.aggregate() == group)
            .or_else(|| self.row_for(key, tasks))
    }
    pub fn toggle_pin(&mut self) {
        if self.selected.iter().all(|k| self.pinned.contains(k)) {
            self.pinned.retain(|k| !self.selected.contains(k));
        } else {
            self.pinned.extend(self.selected.iter().copied());
        }
    }
    pub fn row_for(&self, key: ProcessKey, tasks: &[Process]) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| tasks[r.index].key == key && !r.aggregate())
            .or_else(|| {
                self.rows
                    .iter()
                    .position(|r| r.indices().any(|i| tasks[i].key == key))
            })
    }
    pub fn select(&mut self, idx: usize, tasks: &[Process], ctrl: bool, shift: bool) {
        let Some(row) = self.rows.get(idx) else {
            return;
        };
        let key = tasks[row.index].key;
        let start = if shift {
            self.anchor
                .and_then(|key| self.row_for(key, tasks))
                .unwrap_or(idx)
        } else {
            idx
        };
        let remove = ctrl && !shift && row.indices().all(|i| self.selected.contains(&tasks[i].key));
        if !ctrl {
            self.selected.clear();
        }
        for r in &self.rows[start.min(idx)..=start.max(idx)] {
            for i in r.indices() {
                if remove {
                    self.selected.remove(&tasks[i].key);
                } else {
                    self.selected.insert(tasks[i].key);
                }
            }
        }
        self.focus = Some((key, row.aggregate()));
        if !shift || self.anchor.is_none() {
            self.anchor = Some(key);
        }
    }
    pub fn select_all(&mut self, tasks: &[Process]) {
        self.selected = self
            .rows
            .iter()
            .flat_map(|r| r.indices().map(|i| tasks[i].key))
            .collect();
    }
}

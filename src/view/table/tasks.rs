use super::*;

impl TaskTable {
    pub fn sort(&mut self, by: Column) {
        self.descending = if self.by == by {
            !self.descending
        } else {
            !matches!(
                by,
                Column::Name | Column::User | Column::State | Column::Pid | Column::Parent
            )
        };
        self.by = by;
    }
    pub fn toggle_column(&mut self, c: Column) {
        if c == Column::Name {
            return;
        }
        if self.columns.contains(&c) {
            self.columns.retain(|v| *v != c);
            if self.by == c {
                self.sort(Column::Name);
            }
        } else {
            self.columns.push(c);
            self.columns
                .sort_by_key(|v| Column::ALL.iter().position(|k| k == v));
        }
    }
    pub fn rebuild(&mut self, tasks: &[Process]) {
        self.update(tasks, None);
    }
    pub fn update(&mut self, tasks: &[Process], previous: Option<&[Process]>) {
        // Preserve the order under the pointer while refreshing measurements.
        // Stable identities are essential because process indices can change.
        let ranks = previous.map(|old| {
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(i, row)| Some((old.get(row.index)?.key, i)))
                .collect::<HashMap<_, _>>()
        });
        self.pinned
            .retain(|k| tasks.binary_search_by_key(k, |p| p.key).is_ok());

        let q = terms(&self.query);
        let ctx = Rows {
            table: self,
            tasks,
            ranks,
            uid: current_uid(),
            searching: !q.is_empty(),
        };
        let matching = ctx.matching(&q);
        let mut rows = Vec::with_capacity(matching.len());
        let matched = matching.len();
        match self.view {
            View::List => {
                rows.extend(matching.into_iter().map(|i| ctx.row(i)));
                ctx.sort(&mut rows);
            }
            View::Apps | View::Map | View::Users => ctx.groups(matching, &mut rows),
            View::Tree => ctx.tree(matching, &mut rows),
        }
        self.matched = matched;
        self.update_selection(tasks, &rows);
        self.rows = rows;
    }
    fn update_selection(&mut self, tasks: &[Process], rows: &[TaskRow]) {
        if !self.selected.is_empty() {
            let visible: HashSet<_> = rows
                .iter()
                .flat_map(|r| r.indices().map(|i| tasks[i].key))
                .collect();
            self.selected.retain(|k| visible.contains(k));
        }
        if self.open.len() > tasks.len().saturating_mul(2) + 64 {
            let apps: HashSet<_> = tasks.iter().map(app).collect();
            let users: HashSet<_> = tasks.iter().map(|p| p.identity.uid).collect();
            self.open.retain(|g| match g {
                Group::App(..) => apps.contains(g),
                Group::User(uid) => users.contains(uid),
                Group::Branch(k) => tasks.binary_search_by_key(k, |p| p.key).is_ok(),
            });
        }
    }
}

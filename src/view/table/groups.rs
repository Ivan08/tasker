use super::*;

impl Rows<'_> {
    fn collect_groups(&self, matching: Vec<usize>) -> HashMap<Group, TaskRow> {
        let mut groups = HashMap::<Group, TaskRow>::new();
        for i in matching {
            let p = &self.tasks[i];
            groups
                .entry(if self.table.view == View::Users {
                    Group::User(p.identity.uid)
                } else {
                    app(p)
                })
                .and_modify(|g| {
                    g.members.push(i);
                    g.pinned |= self.table.pinned.contains(&p.key);
                    g.usage += p.usage;
                    g.threads = g.threads.saturating_add(p.threads);
                    g.virtual_size = g.virtual_size.saturating_add(p.virtual_size);
                })
                .or_insert_with(|| self.row(i));
        }

        groups
    }

    pub(super) fn groups(&self, matching: Vec<usize>, rows: &mut Vec<TaskRow>) {
        let groups = self.collect_groups(matching);
        let mut grouped: Vec<_> = groups
            .into_iter()
            .map(|(key, mut r)| {
                if r.count() > 1 || self.table.view == View::Users {
                    r.expanded = self.table.view != View::Map
                        && (self.table.open.contains(&key) || self.searching);
                    r.group = Some(key);
                }
                r
            })
            .collect();
        self.sort(&mut grouped);
        for r in grouped {
            if r.expanded {
                let mut members: Vec<_> = r
                    .indices()
                    .map(|i| TaskRow {
                        depth: 1,
                        ..self.row(i)
                    })
                    .collect();
                self.sort(&mut members);
                rows.push(r);
                rows.extend(members);
            } else {
                rows.push(r);
            }
        }
    }
}

impl SocketTable {
    pub(super) fn group(&mut self, snap: &Snapshot, indices: Vec<usize>, searching: bool) {
        let mut keys = Vec::new();
        let mut groups = HashMap::<String, Vec<usize>>::new();
        for i in indices {
            let key = socket_group(&snap.connections[i], snap);
            groups
                .entry(key.clone())
                .or_insert_with(|| {
                    keys.push(key);
                    Vec::new()
                })
                .push(i);
        }
        for key in keys {
            let grp = &groups[&key];
            if grp.len() == 1 {
                self.rows.push(SocketRow::new(grp[0]));
                continue;
            }
            let expanded = self.open.contains(&key) || searching;
            self.rows.push(SocketRow {
                index: grp[0],
                group: Some(key),
                count: grp.len(),
                child: false,
                expanded,
            });
            if expanded {
                self.rows.extend(grp.iter().map(|&i| SocketRow {
                    child: true,
                    ..SocketRow::new(i)
                }));
            }
        }
    }
}

fn socket_group(c: &Connection, snap: &Snapshot) -> String {
    owner(c, snap).map_or_else(
        || format!("{}:?", c.uid),
        |p| {
            let id = &p.identity;
            format!(
                "{}:{}",
                id.uid,
                if id.path.is_empty() {
                    &id.name
                } else {
                    &id.path
                }
            )
        },
    )
}

impl TaskTable {
    pub fn toggle(&mut self, group: Group) {
        if !self.open.remove(&group) {
            self.open.insert(group);
        }
    }
    pub fn all_branches(&mut self, tasks: &[Process], expand: bool) {
        if expand {
            for p in tasks {
                self.open.insert(match self.view {
                    View::Tree => Group::Branch(p.key),
                    View::Users => Group::User(p.identity.uid),
                    _ => app(p),
                });
            }
        } else {
            self.open.clear();
        }
    }
}

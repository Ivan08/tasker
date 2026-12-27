use super::*;

impl SocketTable {
    pub fn columns(&self) -> Vec<SocketColumn> {
        SocketColumn::ALL
            .into_iter()
            .filter(|&col| self.show_path || col != SocketColumn::Path)
            .collect()
    }
    pub fn sort(&mut self, by: SocketColumn) {
        self.descending = if self.by == by {
            !self.descending
        } else {
            matches!(by, SocketColumn::Recv | SocketColumn::Sent)
        };
        self.by = by;
    }
    pub fn rebuild(&mut self, snap: &Snapshot) {
        self.update(snap, None);
    }
    pub fn update(&mut self, snap: &Snapshot, previous: Option<&Snapshot>) {
        if !self.pinned.is_empty() {
            let ids: HashSet<_> = snap.connections.iter().map(|c| c.id).collect();
            self.pinned.retain(|id| ids.contains(id));
        }
        let q = terms(&self.query);

        let mut indices = self.matching(snap, &q);
        self.count(&snap.connections, &indices);
        self.order(snap, previous, &mut indices);
        self.rows.clear();
        if self.grouped {
            self.group(snap, indices, !q.is_empty());
        } else {
            self.rows.extend(indices.into_iter().map(SocketRow::new));
        }
        self.reconcile(&snap.connections);
    }
    fn matching(&self, snap: &Snapshot, q: &[String]) -> Vec<usize> {
        let uid = current_uid();
        let list = &snap.connections;
        list.iter()
            .enumerate()
            .filter(|(_, c)| {
                (!self.mine
                    || c.owners
                        .iter()
                        .any(|key| snap.process(*key).is_some_and(|p| p.identity.uid == uid)))
                    && (!self.owned || !c.owners.is_empty())
                    && self.protocol.matches(c)
                    && self.state.matches(c)
                    && filters::socket_matches(c, snap, q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn count(&mut self, list: &[Connection], indices: &[usize]) {
        self.matched = indices.len();
        self.listens = 0;
        self.established = 0;
        self.udp = 0;
        for &idx in indices {
            let c = &list[idx];
            self.listens += usize::from(c.state == SocketState::LISTEN);
            self.established += usize::from(c.state == SocketState::ESTABLISHED);
            self.udp += usize::from(c.id.protocol == Protocol::Udp);
        }
    }
    fn reconcile(&mut self, list: &[Connection]) {
        if self
            .focused_group
            .as_ref()
            .is_some_and(|key| !self.rows.iter().any(|r| r.group.as_ref() == Some(key)))
        {
            self.focused_group = None;
        }
        if self.selected.is_some_and(|id| {
            !self
                .rows
                .iter()
                .any(|r| r.group.is_none() && list[r.index].id == id)
        }) {
            self.selected = None;
        }
    }
    pub fn selected<'a>(&self, snap: &'a Snapshot) -> Option<&'a Connection> {
        let id = self.selected?;
        snap.connections.iter().find(|c| c.id == id)
    }
}

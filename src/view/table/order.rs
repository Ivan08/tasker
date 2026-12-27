use super::*;

impl Rows<'_> {
    pub(super) fn row(&self, i: usize) -> TaskRow {
        let mut r = TaskRow::new(i, self.tasks);
        r.pinned = self.table.pinned.contains(&self.tasks[i].key);
        r
    }

    pub(super) fn sort(&self, rows: &mut [TaskRow]) {
        rows.sort_unstable_by(|a, b| self.order(a, b));
    }

    pub(super) fn order(&self, a: &TaskRow, b: &TaskRow) -> Ordering {
        let (l, r) = (&self.tasks[a.index], &self.tasks[b.index]);
        if a.pinned != b.pinned {
            return b.pinned.cmp(&a.pinned);
        }
        let cmp = rank(&self.ranks, &l.key, &r.key);
        if !cmp.is_eq() {
            return cmp;
        }
        let ord = self.compare(a, b);
        direction(ord, self.table.descending).then(l.key.pid.cmp(&r.key.pid))
    }

    fn compare(&self, a: &TaskRow, b: &TaskRow) -> Ordering {
        let (l, r) = (&self.tasks[a.index], &self.tasks[b.index]);
        match self.table.by {
            Column::Name => cmp_name(a.name(self.tasks), b.name(self.tasks)),
            Column::User => l.identity.user.cmp(&r.identity.user),
            Column::Pid => l.key.pid.cmp(&r.key.pid),
            Column::Parent => l.parent.cmp(&r.parent),
            Column::Threads => a.threads.cmp(&b.threads),
            Column::Virtual => a.virtual_size.cmp(&b.virtual_size),
            Column::Nice => l.nice.cmp(&r.nice),
            Column::State => l.state.0.cmp(&r.state.0),
            col => compare_usage(col, a.usage, b.usage),
        }
    }
}

fn compare_usage(col: Column, x: Resources, y: Resources) -> Ordering {
    match col {
        Column::Cpu => x.cpu.total_cmp(&y.cpu),
        Column::Ram => x.rss.cmp(&y.rss),
        Column::Read => {
            x.io.map(|v| v.input)
                .partial_cmp(&y.io.map(|v| v.input))
                .unwrap_or(Ordering::Equal)
        }
        Column::Write => {
            x.io.map(|v| v.output)
                .partial_cmp(&y.io.map(|v| v.output))
                .unwrap_or(Ordering::Equal)
        }
        Column::GpuMemory => x.gpu_memory.cmp(&y.gpu_memory),
        Column::Gpu => x.gpu.unwrap_or(-1.).total_cmp(&y.gpu.unwrap_or(-1.)),
        Column::Tcp => x
            .tcp
            .map(|v| v.total())
            .partial_cmp(&y.tcp.map(|v| v.total()))
            .unwrap_or(Ordering::Equal),
        _ => Ordering::Equal,
    }
}

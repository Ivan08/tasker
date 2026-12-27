use super::*;

impl TaskRow {
    pub(super) fn new(index: usize, tasks: &[Process]) -> Self {
        let p = &tasks[index];
        Self {
            index,
            pinned: false,
            group: None,
            members: Vec::new(),
            depth: 0,
            expanded: false,
            usage: p.usage,
            threads: p.threads,
            virtual_size: p.virtual_size,
        }
    }

    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.index).chain(self.members.iter().copied())
    }
    pub fn count(&self) -> usize {
        self.members.len() + 1
    }
    pub fn user_group(&self) -> bool {
        matches!(self.group, Some(Group::User(_)))
    }
    pub(super) fn aggregate(&self) -> bool {
        self.count() > 1 || self.user_group()
    }
    pub(super) fn name<'a>(&self, tasks: &'a [Process]) -> &'a str {
        let p = &tasks[self.index].identity;
        if self.user_group() { &p.user } else { &p.name }
    }
    pub fn cell(&self, col: Column, tasks: &[Process]) -> String {
        let p = &tasks[self.index];
        match col {
            Column::Name => self.name(tasks).to_owned(),
            Column::User => p.identity.user.to_string(),
            Column::Threads => self.threads.to_string(),
            Column::Virtual => bytes(self.virtual_size),
            Column::Pid | Column::Parent | Column::Nice | Column::State => {
                self.process_cell(col, p)
            }
            _ => self.measurement(col),
        }
    }

    fn measurement(&self, col: Column) -> String {
        match col {
            Column::Cpu => percent(self.usage.cpu),
            Column::Ram => bytes(self.usage.rss),
            Column::Read => rate_cell(self.usage.io.map(|r| r.input)),
            Column::Write => rate_cell(self.usage.io.map(|r| r.output)),
            Column::GpuMemory => self.usage.gpu_memory.map_or_else(|| NA.into(), bytes),
            Column::Gpu => self.usage.gpu.map_or_else(|| NA.into(), percent),
            Column::Tcp => rate_cell(self.usage.tcp.map(|r| r.total())),
            _ => NA.into(),
        }
    }

    fn process_cell(&self, col: Column, p: &Process) -> String {
        if self.aggregate() {
            return NA.into();
        }
        match col {
            Column::Pid => p.key.pid.to_string(),
            Column::Parent => p.parent.to_string(),
            Column::State => p.state.label().to_owned(),
            Column::Nice => p.nice.to_string(),
            _ => NA.into(),
        }
    }
}

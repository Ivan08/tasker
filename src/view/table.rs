use super::{NA, bytes, percent, rate_cell};
use crate::linux::{
    Connection, Process, ProcessKey, Protocol, Resources, Snapshot, SocketState, current_uid,
};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub enum View {
    Apps,
    Users,
    Tree,
    #[default]
    List,
    Map,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum Column {
    Name,
    Pid,
    User,
    Cpu,
    Ram,
    Gpu,
    GpuMemory,
    Read,
    Write,
    Tcp,
    State,
    Threads,
    Parent,
    Nice,
    Virtual,
}

impl Column {
    pub const ALL: [Self; 15] = [
        Self::Name,
        Self::Pid,
        Self::User,
        Self::Cpu,
        Self::Ram,
        Self::Gpu,
        Self::GpuMemory,
        Self::Read,
        Self::Write,
        Self::Tcp,
        Self::State,
        Self::Threads,
        Self::Parent,
        Self::Nice,
        Self::Virtual,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Процесс",
            Self::Pid => "PID",
            Self::User => "Владелец",
            Self::Cpu => "CPU",
            Self::Ram => "Память",
            Self::Read => "Чтение",
            Self::Write => "Запись",
            Self::Tcp => "Сеть TCP",
            Self::Gpu => "GPU",
            Self::GpuMemory => "Память GPU",
            Self::State => "Состояние",
            Self::Threads => "Потоки",
            Self::Parent => "PPID",
            Self::Nice => "Nice",
            Self::Virtual => "Вирт. память",
        }
    }
    pub fn width(self) -> i32 {
        match self {
            Self::Name => 177,
            Self::Pid | Self::Parent => 80,
            Self::User => 100,
            Self::Cpu | Self::Gpu => 73,
            Self::Ram => 95,
            Self::GpuMemory => 107,
            Self::Read | Self::Write | Self::Tcp => 100,
            Self::State => 106,
            Self::Threads => 84,
            Self::Nice => 60,
            Self::Virtual => 120,
        }
    }
    pub fn right(self) -> bool {
        !matches!(self, Self::Name | Self::User | Self::State)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Group {
    App(u32, Arc<str>),
    User(u32),
    Branch(ProcessKey),
}

#[derive(Debug, Clone)]
pub struct TaskRow {
    pub pinned: bool,
    pub index: usize,
    pub group: Option<Group>,
    pub members: Vec<usize>,
    pub depth: usize,
    pub expanded: bool,
    pub usage: Resources,
    pub threads: u32,
    pub virtual_size: u64,
}

impl TaskRow {
    fn new(index: usize, tasks: &[Process]) -> Self {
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
    fn aggregate(&self) -> bool {
        self.count() > 1 || self.user_group()
    }
    fn name<'a>(&self, tasks: &'a [Process]) -> &'a str {
        let p = &tasks[self.index].identity;
        if self.user_group() { &p.user } else { &p.name }
    }
    pub fn cell(&self, col: Column, tasks: &[Process]) -> String {
        let p = &tasks[self.index];
        match col {
            Column::Name => self.name(tasks).to_owned(),
            Column::User => p.identity.user.to_string(),
            Column::Cpu => percent(self.usage.cpu),
            Column::Ram => bytes(self.usage.rss),
            Column::Read => rate_cell(self.usage.io.map(|r| r.input)),
            Column::Write => rate_cell(self.usage.io.map(|r| r.output)),
            Column::GpuMemory => self.usage.gpu_memory.map_or_else(|| NA.into(), bytes),
            Column::Gpu => self.usage.gpu.map_or_else(|| NA.into(), percent),
            Column::Tcp => rate_cell(self.usage.tcp.map(|r| r.total())),
            Column::Threads => self.threads.to_string(),
            Column::Virtual => bytes(self.virtual_size),
            _ if self.aggregate() => NA.into(),
            Column::Pid => p.key.pid.to_string(),
            Column::Parent => p.parent.to_string(),
            Column::State => p.state.label().to_owned(),
            Column::Nice => p.nice.to_string(),
        }
    }
}

fn app(p: &Process) -> Group {
    let source = if p.identity.path.is_empty() {
        &p.identity.name
    } else {
        &p.identity.path
    };
    Group::App(p.identity.uid, Arc::from(source.as_str()))
}

fn terms(input: &str) -> Vec<String> {
    input
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn task_matches(task: &Process, terms: &[String]) -> bool {
    terms.is_empty()
        || terms.iter().any(|q| {
            if let Ok(pid) = q.strip_prefix("pid:").unwrap_or(q).parse::<u32>() {
                return task.key.pid == pid;
            }
            task.identity.name.to_lowercase().contains(q)
                || task.identity.path.to_lowercase().contains(q)
                || task.identity.user.to_lowercase().contains(q)
                || task.state.label().to_lowercase().contains(q)
        })
}

pub struct TaskTable {
    pub view: View,
    pub by: Column,
    pub descending: bool,
    pub mine: bool,
    pub columns: Vec<Column>,
    pub pinned: HashSet<ProcessKey>,
    pub hide_kernel: bool,
    focus: Option<(ProcessKey, bool)>,
    pub open: HashSet<Group>,
    pub rows: Vec<TaskRow>,
    pub matched: usize,
    pub selected: HashSet<ProcessKey>,
    pub anchor: Option<ProcessKey>,
    pub query: String,
    pub map_cpu: bool,
}

impl Default for TaskTable {
    fn default() -> Self {
        use Column::*;
        Self {
            view: View::List,
            by: Ram,
            descending: true,
            mine: false,
            pinned: HashSet::new(),
            hide_kernel: false,
            focus: None,
            columns: vec![Name, Pid, Cpu, Ram, Gpu, GpuMemory, Read, Write, State],
            open: HashSet::new(),
            rows: Vec::new(),
            matched: 0,
            selected: HashSet::new(),
            anchor: None,
            query: String::new(),
            map_cpu: false,
        }
    }
}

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
        let uid = current_uid();
        let q = terms(&self.query);
        let matching: Vec<usize> = tasks
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                (!self.mine || p.identity.uid == uid)
                    && (!self.hide_kernel || !p.identity.kernel)
                    && task_matches(p, &q)
            })
            .map(|(i, _)| i)
            .collect();
        self.matched = matching.len();
        let order = |a: &TaskRow, b: &TaskRow| {
            let (l, r) = (&tasks[a.index], &tasks[b.index]);
            if a.pinned != b.pinned {
                return b.pinned.cmp(&a.pinned);
            }
            if let Some(ref ranks) = ranks {
                let pos = |key| ranks.get(&key).copied().unwrap_or(usize::MAX);
                let cmp = pos(l.key).cmp(&pos(r.key));
                if !cmp.is_eq() {
                    return cmp;
                }
            }
            let (x, y) = (a.usage, b.usage);
            let ord = match self.by {
                Column::Name => cmp_name(a.name(tasks), b.name(tasks)),
                Column::User => l.identity.user.cmp(&r.identity.user),
                Column::Pid => l.key.pid.cmp(&r.key.pid),
                Column::Parent => l.parent.cmp(&r.parent),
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
                Column::Threads => a.threads.cmp(&b.threads),
                Column::Virtual => a.virtual_size.cmp(&b.virtual_size),
                Column::Nice => l.nice.cmp(&r.nice),
                Column::State => l.state.0.cmp(&r.state.0),
            };
            direction(ord, self.descending).then(l.key.pid.cmp(&r.key.pid))
        };
        let row = |i| {
            let mut r = TaskRow::new(i, tasks);
            r.pinned = self.pinned.contains(&tasks[i].key);
            r
        };
        let mut rows = Vec::with_capacity(matching.len());
        match self.view {
            View::List => {
                rows.extend(matching.into_iter().map(row));
                rows.sort_unstable_by(order);
            }
            View::Apps | View::Map | View::Users => {
                let mut groups = HashMap::<Group, TaskRow>::new();
                for i in matching {
                    let p = &tasks[i];
                    groups
                        .entry(if self.view == View::Users {
                            Group::User(p.identity.uid)
                        } else {
                            app(p)
                        })
                        .and_modify(|g| {
                            g.members.push(i);
                            g.pinned |= self.pinned.contains(&p.key);
                            g.usage += p.usage;
                            g.threads = g.threads.saturating_add(p.threads);
                            g.virtual_size = g.virtual_size.saturating_add(p.virtual_size);
                        })
                        .or_insert_with(|| row(i));
                }
                let mut grouped: Vec<_> = groups
                    .into_iter()
                    .map(|(key, mut r)| {
                        if r.count() > 1 || self.view == View::Users {
                            r.expanded = self.view != View::Map
                                && (self.open.contains(&key) || !q.is_empty());
                            r.group = Some(key);
                        }
                        r
                    })
                    .collect();
                grouped.sort_unstable_by(order);
                for r in grouped {
                    if r.expanded {
                        let mut members: Vec<_> = r
                            .indices()
                            .map(|i| TaskRow { depth: 1, ..row(i) })
                            .collect();
                        members.sort_unstable_by(order);
                        rows.push(r);
                        rows.extend(members);
                    } else {
                        rows.push(r);
                    }
                }
            }
            View::Tree => {
                let by_pid: HashMap<_, _> = tasks
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (p.key.pid, i))
                    .collect();
                let mut shown = HashSet::new();
                for mut i in matching {
                    while shown.insert(i) {
                        if q.is_empty() {
                            break;
                        }
                        let Some(&j) = by_pid.get(&tasks[i].parent) else {
                            break;
                        };
                        if (self.mine && tasks[j].identity.uid != uid)
                            || (self.hide_kernel && tasks[j].identity.kernel)
                        {
                            break;
                        }
                        i = j;
                    }
                }
                let mut children = HashMap::<usize, Vec<usize>>::new();
                let mut roots = Vec::new();
                for &i in &shown {
                    if let Some(&j) = by_pid.get(&tasks[i].parent)
                        && i != j
                        && shown.contains(&j)
                        && tasks[j].key.start <= tasks[i].key.start
                    {
                        children.entry(j).or_default().push(i);
                    } else {
                        roots.push(i);
                    }
                }
                let sorted =
                    |v: &mut Vec<usize>| v.sort_unstable_by(|&a, &b| order(&row(b), &row(a)));
                sorted(&mut roots);
                for list in children.values_mut() {
                    sorted(list);
                }
                let mut stack: Vec<_> = roots.into_iter().map(|i| (i, 0)).collect();
                let mut visited = HashSet::new();
                while let Some((i, depth)) = stack.pop() {
                    if !visited.insert(i) {
                        continue;
                    }
                    let mut r = TaskRow { depth, ..row(i) };
                    if let Some(list) = children.get(&i) {
                        let branch = Group::Branch(tasks[i].key);
                        r.expanded = !q.is_empty() || self.open.contains(&branch);
                        if r.expanded {
                            stack.extend(list.iter().map(|&j| (j, depth + 1)));
                        }
                        r.group = Some(branch);
                    }
                    rows.push(r);
                }
            }
        }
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
        self.rows = rows;
    }
}

fn direction(o: Ordering, descending: bool) -> Ordering {
    if descending { o.reverse() } else { o }
}

fn cmp_name(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketColumn {
    Process,
    Pid,
    Path,
    Protocol,
    Local,
    Port,
    Remote,
    PeerPort,
    State,
    Recv,
    Sent,
}

impl SocketColumn {
    pub const ALL: [Self; 11] = [
        Self::Process,
        Self::Pid,
        Self::Path,
        Self::Protocol,
        Self::Local,
        Self::Port,
        Self::Remote,
        Self::PeerPort,
        Self::State,
        Self::Recv,
        Self::Sent,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Process => "Процесс",
            Self::Path => "Путь к процессу",
            Self::Pid => "PID",
            Self::Protocol => "Протокол",
            Self::Local => "Локальный IP",
            Self::Port => "Порт",
            Self::Remote => "Удалённый IP",
            Self::PeerPort => "Порт",
            Self::State => "Состояние",
            Self::Recv => "Приём",
            Self::Sent => "Отдача",
        }
    }
    pub fn width(self) -> i32 {
        match self {
            Self::Process => 175,
            Self::Path => 236,
            Self::Pid => 83,
            Self::Port | Self::PeerPort => 69,
            Self::Protocol => 96,
            Self::Local | Self::Remote => 144,
            Self::State => 136,
            Self::Recv | Self::Sent => 101,
        }
    }
    pub fn right(self) -> bool {
        matches!(
            self,
            Self::Pid | Self::Port | Self::PeerPort | Self::Recv | Self::Sent
        )
    }
}

pub fn owner<'a>(c: &Connection, s: &'a Snapshot) -> Option<&'a Process> {
    c.owners.first().and_then(|k| s.process(*k))
}

pub fn socket_cell(c: &Connection, col: SocketColumn, s: &Snapshot) -> String {
    let id = c.id;
    use SocketColumn::*;
    match col {
        Process => owner(c, s).map_or_else(
            || {
                if c.state == SocketState(6) {
                    "Ядро".into()
                } else {
                    format!("UID {}", c.uid)
                }
            },
            |p| p.identity.name.clone(),
        ),
        Path => {
            let paths: Vec<_> = c
                .owners
                .iter()
                .filter_map(|&k| s.process(k))
                .map(|p| p.identity.path.as_str())
                .filter(|p| !p.is_empty())
                .collect();
            if paths.is_empty() {
                NA.to_owned()
            } else {
                paths.join(" · ")
            }
        }
        Pid => c
            .owners
            .first()
            .map_or_else(|| NA.into(), |p| p.pid.to_string()),
        Protocol => id.protocol_name().into(),
        Local => id.local.ip().to_string(),
        Port => id.local.port().to_string(),
        Remote | PeerPort if id.remote.port() == 0 && id.remote.ip().is_unspecified() => NA.into(),
        Remote => id.remote.ip().to_string(),
        PeerPort => id.remote.port().to_string(),
        State => c.state.label().into(),
        Recv => rate_cell(c.rates.map(|r| r.input)),
        Sent => rate_cell(c.rates.map(|r| r.output)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ProtoFilter {
    #[default]
    All,
    Tcp,
    Tcp4,
    Tcp6,
    Udp,
    Udp4,
    Udp6,
}
impl ProtoFilter {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Tcp,
        Self::Tcp4,
        Self::Tcp6,
        Self::Udp,
        Self::Udp4,
        Self::Udp6,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все протоколы",
            Self::Tcp => "TCP",
            Self::Tcp4 => "TCP · IPv4",
            Self::Tcp6 => "TCP · IPv6",
            Self::Udp => "UDP",
            Self::Udp4 => "UDP · IPv4",
            Self::Udp6 => "UDP · IPv6",
        }
    }
    fn matches(self, c: &Connection) -> bool {
        let tcp = c.id.protocol == Protocol::Tcp;
        let ipv4 = c.id.local.is_ipv4();
        match self {
            Self::All => true,
            Self::Tcp => tcp,
            Self::Tcp4 => tcp && ipv4,
            Self::Tcp6 => tcp && !ipv4,
            Self::Udp => !tcp,
            Self::Udp4 => !tcp && ipv4,
            Self::Udp6 => !tcp && !ipv4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum StateFilter {
    #[default]
    All,
    Listen,
    Connected,
    Waiting,
    Unconnected,
}
impl StateFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Listen,
        Self::Connected,
        Self::Waiting,
        Self::Unconnected,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все состояния",
            Self::Listen => "Слушают",
            Self::Connected => "Соединены",
            Self::Waiting => "Переходные",
            Self::Unconnected => "Без связи · UDP",
        }
    }
    fn matches(self, c: &Connection) -> bool {
        match self {
            Self::All => true,
            Self::Listen => c.state == SocketState::LISTEN,
            Self::Connected => c.state == SocketState::ESTABLISHED,
            Self::Waiting => !matches!(c.state.0, 0 | 1 | 10),
            Self::Unconnected => c.state == SocketState::UNCONNECTED,
        }
    }
}

#[derive(Clone)]
pub struct SocketRow {
    pub index: usize,
    pub group: Option<String>,
    pub count: usize,
    pub child: bool,
    pub expanded: bool,
}
impl SocketRow {
    fn new(i: usize) -> Self {
        Self {
            index: i,
            group: None,
            count: 1,
            child: false,
            expanded: false,
        }
    }
}

pub struct SocketTable {
    pub show_path: bool,
    pub rows: Vec<SocketRow>,
    pub query: String,
    pub protocol: ProtoFilter,
    pub state: StateFilter,
    pub by: SocketColumn,
    pub descending: bool,
    pub grouped: bool,
    pub mine: bool,
    pub owned: bool,
    pub pinned: HashSet<crate::linux::SocketId>,
    pub focused_group: Option<String>,
    pub open: HashSet<String>,
    pub selected: Option<crate::linux::SocketId>,
    pub matched: usize,
    pub listens: usize,
    pub established: usize,
    pub udp: usize,
}
impl Default for SocketTable {
    fn default() -> Self {
        Self {
            rows: vec![],
            query: String::new(),
            protocol: ProtoFilter::All,
            state: StateFilter::All,
            show_path: false,
            by: SocketColumn::Port,
            descending: false,
            grouped: false,
            mine: false,
            owned: false,
            pinned: HashSet::new(),
            focused_group: None,
            open: HashSet::new(),
            selected: None,
            matched: 0,
            listens: 0,
            established: 0,
            udp: 0,
        }
    }
}

fn socket_matches(c: &Connection, s: &Snapshot, terms: &[String]) -> bool {
    terms.is_empty()
        || terms.iter().any(|q| {
            if let Some(value) = q.strip_prefix("pid:") {
                return value
                    .parse::<u32>()
                    .is_ok_and(|pid| c.owners.iter().any(|p| p.pid == pid));
            }
            if let Some(value) = q.strip_prefix("port:") {
                return value
                    .parse::<u16>()
                    .is_ok_and(|port| c.id.local.port() == port || c.id.remote.port() == port);
            }
            if let Ok(n) = q.parse::<u32>() {
                return u32::from(c.id.local.port()) == n
                    || u32::from(c.id.remote.port()) == n
                    || c.owners.iter().any(|p| p.pid == n);
            }
            c.owners.iter().any(|key| {
                s.process(*key)
                    .is_some_and(|p| task_matches(p, std::slice::from_ref(q)))
            }) || c.id.local.to_string().contains(q)
                || c.id.remote.to_string().contains(q)
                || c.id.protocol_name().to_ascii_lowercase().contains(q)
                || c.state.label().to_ascii_lowercase().contains(q)
        })
}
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
        let ranks = previous.map(|old| {
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(i, row)| Some((old.connections.get(row.index)?.id, i)))
                .collect::<HashMap<_, _>>()
        });
        if !self.pinned.is_empty() {
            let ids: HashSet<_> = snap.connections.iter().map(|c| c.id).collect();
            self.pinned.retain(|id| ids.contains(id));
        }
        let q = terms(&self.query);
        let uid = current_uid();
        let list = &snap.connections;
        let mut indices: Vec<_> = list
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                (!self.mine
                    || c.owners
                        .iter()
                        .any(|key| snap.process(*key).is_some_and(|p| p.identity.uid == uid)))
                    && (!self.owned || !c.owners.is_empty())
                    && self.protocol.matches(c)
                    && self.state.matches(c)
                    && socket_matches(c, snap, &q)
            })
            .map(|(i, _)| i)
            .collect();
        self.matched = indices.len();
        self.listens = indices
            .iter()
            .filter(|&&i| list[i].state == SocketState::LISTEN)
            .count();
        self.established = indices
            .iter()
            .filter(|&&i| list[i].state == SocketState::ESTABLISHED)
            .count();
        self.udp = indices
            .iter()
            .filter(|&&i| list[i].id.protocol == Protocol::Udp)
            .count();
        let name = |c: &Connection| owner(c, snap).map_or("", |p| p.identity.name.as_str());
        indices.sort_unstable_by(|&i, &j| {
            let (a, b) = (&list[i], &list[j]);
            let (x, y) = (a.id, b.id);
            let pin = self.pinned.contains(&y).cmp(&self.pinned.contains(&x));
            if !pin.is_eq() {
                return pin;
            }
            if let Some(ref ranks) = ranks {
                let pos = |id| ranks.get(&id).copied().unwrap_or(usize::MAX);
                let cmp = pos(x).cmp(&pos(y));
                if !cmp.is_eq() {
                    return cmp;
                }
            }
            let ord = match self.by {
                SocketColumn::Process => cmp_name(name(a), name(b)),
                SocketColumn::Path => {
                    let path =
                        |c: &Connection| owner(c, snap).map_or("", |p| p.identity.path.as_str());
                    cmp_name(path(a), path(b))
                }
                SocketColumn::Pid => a.owners.first().cmp(&b.owners.first()),
                SocketColumn::Protocol => x.protocol_name().cmp(y.protocol_name()),
                SocketColumn::Local => x.local.ip().cmp(&y.local.ip()),
                SocketColumn::Port => x.local.port().cmp(&y.local.port()),
                SocketColumn::Remote => x.remote.ip().cmp(&y.remote.ip()),
                SocketColumn::PeerPort => x.remote.port().cmp(&y.remote.port()),
                SocketColumn::State => a.state.cmp(&b.state),
                SocketColumn::Recv => a
                    .rates
                    .map_or(-1., |r| r.input)
                    .total_cmp(&b.rates.map_or(-1., |r| r.input)),
                SocketColumn::Sent => a
                    .rates
                    .map_or(-1., |r| r.output)
                    .total_cmp(&b.rates.map_or(-1., |r| r.output)),
            };
            direction(ord, self.descending).then(x.cmp(&y))
        });
        self.rows.clear();
        if self.grouped {
            let mut keys = Vec::new();
            let mut groups = HashMap::<String, Vec<usize>>::new();
            for i in indices {
                let c = &list[i];
                let key = owner(c, snap).map_or_else(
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
                );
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
                let expanded = self.open.contains(&key) || !q.is_empty();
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
        } else {
            self.rows.extend(indices.into_iter().map(SocketRow::new));
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::Identity;
    fn task(pid: u32, parent: u32, name: &str, rss: u64) -> Process {
        Process {
            key: ProcessKey {
                pid,
                start: pid as u64,
            },
            parent,
            identity: Arc::new(Identity {
                name: name.into(),
                uid: current_uid(),
                ..Identity::default()
            }),
            usage: Resources {
                rss,
                ..Default::default()
            },
            ..Process::default()
        }
    }
    #[test]
    fn tree_keeps_ancestors_and_expansion() {
        let tasks = [
            task(1, 0, "init", 12),
            task(2, 1, "child", 16),
            task(3, 2, "bird", 10),
            task(4, 1, "fox", 20),
        ];
        let mut table = TaskTable {
            view: View::Tree,
            ..Default::default()
        };
        table.rebuild(&tasks);
        assert_eq!(table.rows.len(), 1);
        table.toggle(Group::Branch(tasks[0].key));
        table.rebuild(&tasks);
        assert_eq!(table.rows[1].index, 3);
        table.query = "BIRD".into();
        table.rebuild(&tasks);
        assert_eq!(
            table.rows.iter().map(|r| r.depth).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        table.query.clear();
        table.rebuild(&tasks);
        assert_eq!(table.rows.len(), 3);
    }
    #[test]
    fn groups_sum_sort_and_selection_follow_identity() {
        let mut tasks = [
            task(1, 0, "cat", 12),
            task(2, 1, "child", 20),
            task(3, 2, "cat", 10),
        ];
        let mut table = TaskTable {
            view: View::Apps,
            ..Default::default()
        };
        table.rebuild(&tasks);
        assert_eq!(table.rows[0].usage.rss, 22);
        table.select(0, &tasks, false, false);
        assert_eq!(table.selected.len(), 2);
        table.select(1, &tasks, true, false);
        assert_eq!(table.selected.len(), 3);
        tasks[0].key.start = 542;
        table.query = "1 | 2".into();
        table.rebuild(&tasks);
        assert_eq!(table.selected, HashSet::from([tasks[1].key]));
    }

    #[test]
    fn gpu_rank_pin_and_reused_pid() {
        let mut tasks = [
            task(7, 0, "fox", 12),
            task(50, 0, "owl", 18),
            task(70, 0, "cat", 4),
        ];
        tasks[0].usage.gpu_memory = Some(42);
        tasks[2].usage.gpu_memory = Some(128);
        let mut table = TaskTable::default();
        table.sort(Column::GpuMemory);
        table.rebuild(&tasks);
        let order = |t: &TaskTable| t.rows.iter().map(|r| r.index).collect::<Vec<_>>();
        assert_eq!(order(&table), [2, 0, 1]);
        table.select(1, &tasks, false, false);
        table.toggle_pin();
        table.rebuild(&tasks);
        assert_eq!(order(&table), [0, 2, 1]);
        tasks[0].key.start += 1;
        table.rebuild(&tasks);
        assert_eq!(order(&table), [2, 0, 1]);
        assert!(table.selected.is_empty() && table.pinned.is_empty());
    }
    #[test]
    fn mouse_freeze_survives_new_indices_and_tracks_shift_anchor() {
        let old = [task(4, 0, "a", 9), task(6, 0, "b", 6), task(8, 0, "c", 2)];
        let tasks = [
            task(1, 0, "new", 22),
            task(4, 0, "a", 7),
            task(8, 0, "c", 10),
        ];
        let mut table = TaskTable::default();
        table.rebuild(&old);
        table.update(&tasks, Some(&old));
        assert_eq!(
            table.rows.iter().map(|r| r.index).collect::<Vec<_>>(),
            [1, 2, 0]
        );
        table.select(0, &tasks, false, false);
        table.select(2, &tasks, false, true);
        assert_eq!(table.selected.len(), 3);
        assert_eq!(table.focused(&tasks), Some(2));
        table.select(1, &tasks, false, true);
        assert_eq!(table.selected, HashSet::from([tasks[1].key, tasks[2].key]));
        assert_eq!(table.anchor, Some(tasks[1].key));
        table.rebuild(&tasks);
        assert_eq!(table.rows[0].index, 0);
    }

    #[test]
    fn users_sum_resources_and_allow_singletons_to_expand() {
        let mut tasks = [
            task(7, 0, "zed", 12),
            task(8, 0, "fox", 20),
            task(9, 0, "cat", 31),
        ];
        for (i, p) in tasks.iter_mut().enumerate() {
            let id = Arc::make_mut(&mut p.identity);
            id.uid = if i == 2 { 1001 } else { 1000 };
            id.user = if i == 2 { "bob" } else { "alice" }.into();
        }
        let mut table = TaskTable {
            view: View::Users,
            ..Default::default()
        };
        table.sort(Column::Name);
        table.rebuild(&tasks);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0].name(&tasks), "alice");
        assert_eq!(table.rows[0].usage.rss, 32);
        assert!(table.rows[1].user_group());
        table.toggle(Group::User(1001));
        table.rebuild(&tasks);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[2].name(&tasks), "cat");
        table.select(0, &tasks, false, false);
        assert_eq!(table.selected.len(), 2);
        table.query = "pid:8".into();
        table.rebuild(&tasks);
        assert_eq!(table.rows[0].usage.rss, 20);
        assert_eq!(table.rows[1].name(&tasks), "fox");
    }
}

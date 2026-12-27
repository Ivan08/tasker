use super::{NA, bytes, percent, rate_cell};
use crate::linux::{
    Connection, Process, ProcessKey, Protocol, Resources, Snapshot, SocketState, current_uid,
};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

mod columns;
mod filters;
mod groups;
mod order;
mod rows;
mod selection;
mod socket_cells;
mod socket_order;
mod sockets;
mod tasks;
mod tree;

pub use columns::{Column, SocketColumn};
pub use filters::{ProtoFilter, StateFilter};
pub use socket_cells::{owner, socket_cell};

#[cfg(test)]
mod tests;

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub enum View {
    Apps,
    Users,
    Tree,
    #[default]
    List,
    Map,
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

fn direction(o: Ordering, descending: bool) -> Ordering {
    if descending { o.reverse() } else { o }
}

fn cmp_name(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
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

/// Each refresh uses one immutable sort/filter context. Old ranks refer to
/// stable process identities, not indices in the replacement snapshot.
struct Rows<'a> {
    table: &'a TaskTable,
    tasks: &'a [Process],
    ranks: Option<HashMap<ProcessKey, usize>>,
    uid: u32,
    searching: bool,
}

fn rank<T: Eq + Hash>(ranks: &Option<HashMap<T, usize>>, left: &T, right: &T) -> Ordering {
    let Some(ranks) = ranks else {
        return Ordering::Equal;
    };
    let pos = |key| ranks.get(key).copied().unwrap_or(usize::MAX);
    pos(left).cmp(&pos(right))
}

use crate::work::{Outcome, Work};
use tasker::lang::tr;
mod about;
mod canvas;
mod charts;
mod commands;
mod controls;
mod curve;
mod events;
mod icons;
mod inspect;
mod interaction;
mod jobs;
mod layout;
mod management;
mod mini;
mod motion;
mod overlay;
mod performance;
mod preferences;
mod refresh;
mod settings;
mod state;
mod window;
use state::{PointerState, ViewOptions};
pub use window::{draw_cursor, draw_icon, icon_pixels};
mod tables;
#[cfg(test)]
mod tests;

use canvas::*;
use commands::*;
use controls::Control;
use icons::Icon;
use inspect::{Inspection, ProcessTab};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use tasker::linux::{
    self, Connection, CoreKind, Device, Inspect, Page, ProcessKey, Snapshot, System,
    actions::Action,
};
use tasker::view::*;

pub const MIN_WIDTH: i32 = 740;
pub const MIN_HEIGHT: i32 = 495;
pub const START_WIDTH: i32 = 1360;
pub const START_HEIGHT: i32 = 850;
const ROW: i32 = 34;
const HEADER: i32 = 40;
fn page_names() -> [(Page, &'static str, Icon); 4] {
    [
        (Page::Processes, tr("Процессы"), Icon::Tasks),
        (Page::Performance, tr("Производительность"), Icon::Activity),
        (Page::Connections, tr("Подключения"), Icon::Network),
        (Page::Services, tr("Службы"), Icon::Services),
    ]
}
const INTERVALS: [u64; 4] = [500, 1000, 2000, 5000];

#[derive(Default, Copy, Clone, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
impl Mods {
    pub fn from_mask(mask: u32) -> Self {
        Self {
            ctrl: mask & 4 != 0,
            shift: mask & 1 != 0,
            alt: mask & 8 != 0,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub sym: kbvm::Keysym,
    pub ch: Option<char>,
    pub code: u32,
    pub mods: Mods,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Cursor {
    #[default]
    Default,
    Hand,
    Text,
    Resize(u8),
}
#[derive(Clone, Debug)]
pub enum WindowCmd {
    Move,
    Resize(u8),
    Minimize,
    Maximize,
    Close,
    Copy(String),
    Paste,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Scroll {
    Services,
    Tasks,
    Sockets,
    Details,
    Devices,
    Performance,
    Popup,
    Submenu,
    Inspect,
}
#[derive(Clone, Copy, Debug)]
struct Range {
    region: Rect,
    view: i32,
    max: i32,
    step: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CpuView {
    Overview,
    Cores,
    Sensors,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GpuView {
    Overview,
    Sensors,
    Processes,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuKind {
    ServiceFilter,
    Interval,
    Options,
    Task,
    Socket,
    Columns,
    View,
    Protocol,
    State,
    Copy,
    Priority,
    Device,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CopyKind {
    Rows,
    Name,
    Pid,
    Path,
    Local,
    Remote,
    Inspect,
    System,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Terminate,
    Tree,
    Kill,
    Stop,
    Continue,
    Nice(i32),
}
#[derive(Clone)]
struct Hit {
    rect: Rect,
    cmd: Cmd,
    tip: String,
}
struct Item {
    label: String,
    icon: Option<Icon>,
    selected: bool,
    danger: bool,
    cmd: Cmd,
}
impl Item {
    fn new(label: impl Into<String>, cmd: Cmd) -> Self {
        Self {
            label: label.into(),
            cmd,
            icon: None,
            selected: false,
            danger: false,
        }
    }
    fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    fn checked(mut self, v: bool) -> Self {
        self.selected = v;
        self
    }
    fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    fn sep() -> Self {
        Self::new("", Cmd::Nothing)
    }
    fn height(&self) -> i32 {
        if self.label.is_empty() { 9 } else { 32 }
    }
}
struct Menu {
    x: i32,
    y: i32,
    root: Popup,
    child: Option<Popup>,
}
struct Popup {
    items: Vec<Item>,
    width: i32,
    focus: Option<usize>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum InfoPage {
    Help,
    About,
}
enum Dialog {
    Info(InfoPage),
    Settings,
    Change(crate::manager::Request),
    Action {
        action: Action,
        keys: Vec<ProcessKey>,
        title: String,
        description: String,
    },
    Affinity {
        keys: Vec<ProcessKey>,
        selected: HashSet<u32>,
    },
    Inspect(Inspection),
    Waiting {
        id: u64,
        title: String,
    },
    Report {
        title: String,
        lines: Vec<String>,
    },
    Disconnect(Connection),
}
struct Click {
    at: Instant,
    cmd: Cmd,
    point: (i32, i32),
    process: Option<ProcessKey>,
}
struct Notice {
    text: String,
    expires: Instant,
    error: bool,
}

pub struct App {
    pub page: Page,
    pub dirty: bool,
    load_dirty: bool,
    pub paused: bool,
    pub refresh: bool,
    pub interval: u64,
    pub maximized: bool,
    pub out: Vec<WindowCmd>,
    pub pending: Option<(u64, Work)>,
    serial: u64,
    fonts: Option<Fonts>,
    motion: motion::Motion,
    snap: Snapshot,
    ready: bool,
    history: History,
    tasks: TaskTable,
    net: SocketTable,
    pub light: bool,

    frozen: bool,
    search_start: usize,
    paint_scale: f32,
    perf_query: String,
    searching: bool,
    search_all: bool,
    caret: usize,
    hits: Vec<Hit>,
    notice: Option<Notice>,
    scroll: HashMap<Scroll, i32>,
    ranges: HashMap<Scroll, Range>,
    menu: Option<Menu>,
    dialog: Option<Dialog>,
    size: Rect,
    pending_jump: Option<ProcessKey>,
    pub zoom: f32,
    input: PointerState,
    views: ViewOptions,
}

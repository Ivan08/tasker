use crate::work::{Outcome, Work};
mod canvas;
mod charts;
mod curve;
mod events;
mod icons;
mod inspect;
mod layout;
mod motion;
mod overlay;
mod performance;
mod tables;
#[cfg(test)]
mod tests;

use canvas::*;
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
const PAGE_NAMES: [(Page, &str, Icon); 3] = [
    (Page::Processes, "Процессы", Icon::Tasks),
    (Page::Performance, "Производительность", Icon::Activity),
    (Page::Connections, "Подключения", Icon::Network),
];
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
    Tasks,
    Sockets,
    Details,
    Devices,
    Performance,
    Popup,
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
#[derive(Clone, Debug, PartialEq, Eq)]
enum Cmd {
    Nothing,
    Drag,
    Minimize,
    Maximize,
    Close,
    Search,
    Clear,
    Page(Page),
    Pause,
    Refresh,
    Interval(u64),
    Light,
    Help,
    Menu(MenuKind),
    View(View),
    Mine,
    HideSystem,
    Pin,
    Freeze,
    Details,
    MapCpu,
    ToggleOverview,
    AllBranches(bool),
    ShiftColumns(bool),
    Column(Column),
    Sort(Column),
    Row(usize),
    Expand(usize),
    Deselect,
    Connection(usize),
    SocketGroup(usize),
    SortSocket(SocketColumn),
    GroupSockets,
    SocketPath,
    AllCharts,
    Proto(ProtoFilter),
    State(StateFilter),
    JumpProcess(ProcessKey),
    JumpSockets(ProcessKey),
    Disconnect,
    Device(Device),
    CpuView(CpuView),
    CoreFilter(CoreKind),
    Kernel,
    Chart,
    GpuView(GpuView),
    GpuSort,
    Copy(CopyKind),
    Inspect,
    Smart(String),
    InspectTab(ProcessTab),
    Action(Request),
    Affinity,
    CpuId(u32),
    AllCpus,
    Confirm,
    Cancel,
    Scrollbar(Scroll),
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
    items: Vec<Item>,
    x: i32,
    y: i32,
    width: i32,
    focus: Option<usize>,
}
enum Dialog {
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
    Help,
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
    light: bool,
    overview: bool,
    all_charts: bool,
    title_press: Option<(i32, i32)>,
    pause_sort: bool,
    frozen: bool,
    search_start: usize,
    paint_scale: f32,
    details: bool,
    drawer: bool,
    first_column: [usize; 2],
    gpu_view: GpuView,
    gpu_by_load: bool,
    cpu_view: CpuView,
    core_filter: CoreKind,
    kernel: bool,
    perf_query: String,
    searching: bool,
    search_all: bool,
    caret: usize,
    hits: Vec<Hit>,
    pointer: (i32, i32),
    hover: Option<usize>,
    last_move: Instant,
    last_click: Option<Click>,
    tooltip: bool,
    notice: Option<Notice>,
    scroll: HashMap<Scroll, i32>,
    ranges: HashMap<Scroll, Range>,
    dragging: Option<(Scroll, i32, i32)>,
    menu: Option<Menu>,
    dialog: Option<Dialog>,
    size: Rect,
    pending_jump: Option<ProcessKey>,
    pub zoom: f32,
}
impl App {
    pub fn new(page: Page, interval: u64, light: bool, zoom: f32) -> Self {
        Self {
            page,
            interval,
            light,
            zoom,
            dirty: true,
            paused: false,
            refresh: true,
            maximized: false,
            out: Vec::new(),
            pending: None,
            serial: 0,
            fonts: Some(Fonts::default()),
            motion: Default::default(),
            ready: false,
            snap: Snapshot {
                page,
                at: Instant::now(),
                system: System::default(),
                processes: vec![],
                connections: vec![],
                warning: None,
            },
            tasks: TaskTable::default(),
            net: SocketTable::default(),
            history: History::default(),
            overview: true,
            all_charts: false,
            title_press: None,
            pause_sort: true,
            frozen: false,
            search_start: 0,
            paint_scale: 1.,
            details: true,
            drawer: false,
            first_column: [0; 2],
            gpu_view: GpuView::Overview,
            gpu_by_load: false,
            cpu_view: CpuView::Overview,
            core_filter: CoreKind::Unknown,
            kernel: true,
            perf_query: String::new(),
            searching: false,
            search_all: false,
            caret: 0,
            hits: Vec::with_capacity(150),
            pointer: (-1, -1),
            hover: None,
            last_move: Instant::now(),
            last_click: None,
            tooltip: false,
            scroll: HashMap::new(),
            ranges: HashMap::new(),
            dragging: None,
            menu: None,
            dialog: None,
            notice: None,
            size: rect(0, 0, START_WIDTH, START_HEIGHT),
            pending_jump: None,
        }
    }
    pub fn want_gpu(&self) -> bool {
        (self.page == Page::Performance
            && (self.all_charts || matches!(self.history.selected, Device::Gpu(_))))
            || (self.page == Page::Processes
                && (self.tracked_process().is_some()
                    || self
                        .tasks
                        .columns
                        .iter()
                        .any(|c| matches!(c, Column::Gpu | Column::GpuMemory))))
    }
    pub fn tracked_process(&self) -> Option<ProcessKey> {
        if let Some(Dialog::Inspect(dialog)) = &self.dialog {
            return self.snap.process(dialog.key).map(|p| p.key);
        }
        self.single_key().filter(|_| {
            self.page == Page::Processes
                && if self.size.w >= 1002 {
                    self.details
                } else {
                    self.drawer
                }
        })
    }
    pub fn plan(&self, history_only: bool) -> linux::SamplePlan {
        linux::SamplePlan {
            page: self.page,
            tcp: self.tasks.columns.contains(&Column::Tcp),
            gpu: self.want_gpu(),
            drm: self.want_gpu()
                && (self.page != Page::Performance
                    || self.all_charts
                    || matches!(&self.history.selected, Device::Gpu(id) if self.snap.system.gpus.iter()
                    .any(|g|g.name==*id && g.driver!="nvidia"))),
            clients: self.page == Page::Performance
                && !self.all_charts
                && matches!(self.history.selected, Device::Gpu(_))
                && self.gpu_view == GpuView::Processes,
            selected: self.tracked_process(),
            history_only,
        }
    }
    pub fn record_background(&mut self, snap: &Snapshot) {
        if let Some(Dialog::Inspect(dialog)) = &mut self.dialog {
            dialog.record(snap);
        }
        self.history.record(snap);
    }
    pub fn accept(&mut self, snap: Snapshot) {
        if self.page != snap.page {
            return;
        }
        if self.history.latest.is_none() && snap.system.gpus.is_empty() {
            self.tasks
                .columns
                .retain(|c| !matches!(c, Column::Gpu | Column::GpuMemory));
            self.tasks.columns.insert(2, Column::User);
        }
        let freeze = self.ready && self.snap.page == snap.page && self.hold_rows();
        let previous = std::mem::replace(&mut self.snap, snap);
        self.ready = true;
        self.refresh_rows(freeze.then_some(&previous));
        if let Some(key) = self.pending_jump.take() {
            self.jump(key);
        }
        if let Some(Dialog::Inspect(dialog)) = &mut self.dialog {
            dialog.record(&self.snap);
        }
        self.history.record(&self.snap);
        self.dirty = true;
    }
    fn enqueue(&mut self, work: Work) -> Option<u64> {
        if self.pending.is_some() {
            self.notice("Дождитесь выполнения предыдущей команды", true);
            return None;
        }
        self.serial = self.serial.wrapping_add(1);
        self.pending = Some((self.serial, work));
        Some(self.serial)
    }
    fn submit(&mut self, work: Work, title: &str) {
        let Some(id) = self.enqueue(work) else { return };
        self.dialog = Some(Dialog::Waiting {
            id,
            title: title.to_owned(),
        });
        self.dirty = true;
    }
    pub fn completed(&mut self, id: u64, outcome: Outcome) {
        let active = matches!(self.dialog,Some(Dialog::Waiting{id:token,..}) if token==id);
        if active {
            self.dialog = None;
            self.scroll.remove(&Scroll::Inspect);
        }
        match outcome {
            Outcome::Inspect(result) => {
                // A slow /proc read may finish after Esc or after the user
                // has opened another process, including one with the same PID.
                if let Some(Dialog::Inspect(dialog)) = &mut self.dialog
                    && dialog.loading == Some(id)
                {
                    dialog.loading = None;
                    match result {
                        Ok(data) => {
                            dialog.data = Some(data);
                            self.scroll.remove(&Scroll::Inspect);
                        }
                        Err(e) => {
                            self.notice(format!("Не удалось прочитать данные процесса · {e}"), true)
                        }
                    }
                }
            }
            Outcome::Report(title, lines) if active => {
                self.dialog = Some(Dialog::Report { title, lines })
            }
            Outcome::Notice(message, error) => {
                self.notice(message, error);
                self.refresh = true;
            }
            _ => {}
        }
        self.dirty = true;
    }
    pub fn sample_failed(&mut self, message: String) {
        self.snap.warning = Some(message);
        self.dirty = true;
    }
    fn hold_rows(&self) -> bool {
        if self.page == Page::Performance {
            return false;
        }
        if self.dialog.is_some() || self.menu.is_some() {
            return true;
        }
        if !self.pause_sort {
            return false;
        }
        self.hovered()
            .and_then(|i| self.hits.get(i))
            .is_some_and(|h| {
                matches!(
                    h.cmd,
                    Cmd::Row(_) | Cmd::Expand(_) | Cmd::SocketGroup(_) | Cmd::Connection(_)
                )
            })
    }
    fn rebuild(&mut self) {
        self.refresh_rows(None);
    }
    fn refresh_rows(&mut self, old: Option<&Snapshot>) {
        if self.snap.page != self.page {
            return;
        }
        self.frozen = old.is_some();
        match self.page {
            Page::Processes => self
                .tasks
                .update(&self.snap.processes, old.map(|s| s.processes.as_slice())),
            Page::Connections => self.net.update(&self.snap, old),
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
    fn sync_history_target(&mut self) {
        let key = match &self.dialog {
            Some(Dialog::Inspect(dialog)) => Some(dialog.key),
            _ => self.single_key(),
        };
        self.history.set_process(key);
    }
    fn single_key(&self) -> Option<ProcessKey> {
        (self.tasks.selected.len() == 1)
            .then(|| self.tasks.selected.iter().next().copied())
            .flatten()
    }
    fn query(&self) -> &str {
        match self.page {
            Page::Processes => &self.tasks.query,
            Page::Performance => &self.perf_query,
            Page::Connections => &self.net.query,
        }
    }
    fn query_mut(&mut self) -> &mut String {
        match self.page {
            Page::Processes => &mut self.tasks.query,
            Page::Performance => &mut self.perf_query,
            Page::Connections => &mut self.net.query,
        }
    }
    fn notice(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some(Notice {
            text: text.into(),
            error,
            expires: Instant::now() + Duration::from_secs(if error { 6 } else { 3 }),
        });
        self.dirty = true;
    }
    fn offset(&self, id: Scroll) -> i32 {
        self.scroll.get(&id).copied().unwrap_or_default()
    }
    fn scroll_range(&mut self, id: Scroll, region: Rect, content: i32, step: i32) -> i32 {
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
    fn scrollbar(&mut self, c: &mut Canvas, id: Scroll) {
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
            || self.dragging.is_some_and(|(key, _, _)| key == id);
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
    fn thumb(&self, id: Scroll, range: Range) -> (i32, i32) {
        let h =
            ((range.view as f64).powi(2) / (range.view + range.max).max(1) as f64).round() as i32;
        let height = h.max(26).min(range.view);
        let y = (self.offset(id) as f64 * (range.view - height) as f64 / range.max.max(1) as f64)
            .round() as i32;
        (height, range.region.y + y)
    }
    fn hit(&mut self, r: Rect, cmd: Cmd, tip: impl Into<String>) -> bool {
        self.hits.push(Hit {
            rect: r,
            cmd,
            tip: tip.into(),
        });
        r.contains(self.pointer)
    }
    fn hovered(&self) -> Option<usize> {
        self.hits
            .iter()
            .rposition(|h| h.rect.contains(self.pointer))
    }
    pub fn tick(&mut self, now: Instant) {
        if self.frozen && !self.hold_rows() {
            self.rebuild();
        }
        if self.notice.as_ref().is_some_and(|n| n.expires <= now) {
            self.notice = None;
            self.dirty = true;
        }
        if !self.tooltip
            && self.has_tip()
            && now.saturating_duration_since(self.last_move) >= Duration::from_millis(650)
        {
            self.tooltip = true;
            self.dirty = true;
        }
    }
    fn has_tip(&self) -> bool {
        self.hover
            .and_then(|i| self.hits.get(i))
            .is_some_and(|h| !h.tip.is_empty())
    }
    pub fn deadline(&self) -> Option<Instant> {
        let tip =
            (!self.tooltip && self.has_tip()).then(|| self.last_move + Duration::from_millis(650));
        self.notice
            .as_ref()
            .map(|n| n.expires)
            .into_iter()
            .chain(tip)
            .min()
    }
    pub fn animation_deadline(&self) -> Option<Instant> {
        self.motion.deadline()
    }
    pub fn animate(&mut self, buffer: &mut [u8], w: u32, slot: usize) -> Vec<Rect> {
        self.motion.scroll(buffer, w, Instant::now(), slot)
    }
    pub fn paint(&mut self, buffer: &mut [u8], w: u32, h: u32, scale: f32) {
        let mut fonts = self.fonts.take().unwrap();
        let best = (w as f32 / MIN_WIDTH as f32).min(h as f32 / MIN_HEIGHT as f32);
        let mut canvas = Canvas::new(
            buffer,
            w,
            h,
            (scale * self.zoom).min(best).max(0.25),
            &mut fonts,
            Theme::new(self.light),
        );
        let animate = self.ready && !self.paused && self.dialog.is_none();
        canvas.motion = std::mem::take(&mut self.motion);
        canvas
            .motion
            .start(animate.then_some(self.snap.at), self.interval);
        self.size = canvas.size;
        self.paint_scale = canvas.scale;
        self.ranges.clear();
        self.hits.clear();
        self.render(&mut canvas);
        self.overlays(&mut canvas);
        canvas
            .motion
            .finish_frame(canvas.pix.data_mut(), w, Instant::now());
        self.motion = canvas.motion;
        self.fonts = Some(fonts);
        self.hover = self.hovered();
        self.dirty = false;
    }
    pub fn logical_scale(&self, w: u32, h: u32, scale: f32) -> f32 {
        (scale * self.zoom)
            .min(w as f32 / MIN_WIDTH as f32)
            .min(h as f32 / MIN_HEIGHT as f32)
            .max(0.25)
    }
}

pub fn draw_icon(buf: &mut [u8], side: u32) {
    buf.fill(0);
    let mut fonts = Fonts::default();
    let mut canvas = Canvas::new(buf, side, side, 1., &mut fonts, Theme::new(false));
    canvas.icon(Icon::Mark, rect(0, 0, side as i32, side as i32), 0);
}

pub fn icon_pixels() -> Vec<u32> {
    let mut pixels = Vec::new();
    for size in [16u32, 32, 48, 64, 128] {
        let mut buf = vec![0; (size * size * 4) as usize];
        draw_icon(&mut buf, size);
        pixels.extend([size, size]);
        // EWMH uses straight ARGB, wl_shm uses premultiplied ARGB.
        pixels.extend(buf.as_chunks::<4>().0.iter().map(|&px| {
            let alpha = px[3] as u32;
            if alpha == 0 || alpha == 255 {
                return u32::from_le_bytes(px);
            }
            let channel = |byte: u8| (byte as u32 * 255 + alpha / 2) / alpha;
            alpha << 24 | channel(px[2]) << 16 | channel(px[1]) << 8 | channel(px[0])
        }));
    }
    pixels
}

pub fn draw_cursor(buf: &mut [u8]) {
    let mut fonts = Fonts::default();
    let mut canvas = Canvas::new(buf, 24, 24, 1., &mut fonts, Theme::new(false));
    let mut path = tiny_skia::PathBuilder::new();
    path.move_to(2., 2.);
    for &(x, y) in &[
        (2., 19.),
        (7., 14.),
        (11., 22.),
        (14., 20.),
        (10., 13.),
        (17., 13.),
    ] {
        path.line_to(x, y);
    }
    path.close();
    if let Some(p) = path.finish() {
        canvas.stroke(&p, 0x181818, 2.2);
        canvas.fill_path(&p, 0xffffff, 255);
    }
}

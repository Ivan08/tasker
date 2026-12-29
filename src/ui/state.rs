use super::*;

pub(super) struct PointerState {
    pub(super) title_press: Option<(i32, i32)>,
    pub(super) pointer: (i32, i32),
    pub(super) hover: Option<usize>,
    pub(super) last_move: Instant,
    pub(super) last_click: Option<Click>,
    pub(super) tooltip: bool,
    pub(super) dragging: Option<(Scroll, i32, i32)>,
}

impl Default for PointerState {
    fn default() -> Self {
        Self {
            title_press: None,
            pointer: (-1, -1),
            hover: None,
            last_move: Instant::now(),
            last_click: None,
            tooltip: false,
            dragging: None,
        }
    }
}

pub(super) struct ViewOptions {
    pub(super) services: management::Services,
    pub(super) prefs: preferences::Preferences,
    pub(super) overview: bool,
    pub(super) all_charts: bool,
    pub(super) pause_sort: bool,
    pub(super) details: bool,
    pub(super) drawer: bool,
    pub(super) first_column: [usize; 2],
    pub(super) gpu_view: GpuView,
    pub(super) gpu_by_load: bool,
    pub(super) cpu_view: CpuView,
    pub(super) core_filter: CoreKind,
    pub(super) kernel: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            overview: true,
            services: Default::default(),
            prefs: Default::default(),
            all_charts: false,
            pause_sort: true,
            details: true,
            drawer: false,
            first_column: [0; 2],
            gpu_view: GpuView::Overview,
            gpu_by_load: false,
            cpu_view: CpuView::Overview,
            core_filter: CoreKind::Unknown,
            kernel: true,
        }
    }
}

pub(super) fn empty_snapshot(page: Page) -> Snapshot {
    Snapshot {
        page,
        at: Instant::now(),
        system: System::default(),
        processes: vec![],
        connections: vec![],
        warning: None,
    }
}

impl App {
    pub fn new(page: Page, interval: u64, light: bool, zoom: f32) -> Self {
        Self {
            page,
            interval,
            light,
            zoom,
            dirty: true,
            load_dirty: false,
            paused: false,
            refresh: true,
            maximized: false,
            out: Vec::new(),
            pending: None,
            serial: 0,
            fonts: Some(Fonts::default()),
            motion: Default::default(),
            ready: false,
            snap: empty_snapshot(page),
            input: PointerState::default(),
            views: ViewOptions::default(),
            tasks: TaskTable::default(),
            net: SocketTable::default(),
            history: History::default(),
            frozen: false,
            search_start: 0,
            paint_scale: 1.,
            perf_query: String::new(),
            searching: false,
            search_all: false,
            caret: 0,
            hits: Vec::with_capacity(150),
            scroll: HashMap::new(),
            ranges: HashMap::new(),
            menu: None,
            dialog: None,
            notice: None,
            size: rect(0, 0, START_WIDTH, START_HEIGHT),
            pending_jump: None,
        }
    }
}

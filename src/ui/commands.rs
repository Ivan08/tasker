use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Cmd {
    Nothing,
    Scrollbar(Scroll),
    Window(WindowOp),
    Control(ControlOp),
    Table(TableOp),
    Task(TaskOp),
    Socket(SocketOp),
    Plot(PlotOp),
    Dialog(DialogOp),
    Process(ProcessOp),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum WindowOp {
    Close,
    Drag,
    Minimize,
    Maximize,
    Page(Page),
    Help,
    Menu(MenuKind),
    Light,
    Extra(ExtraOp),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ControlOp {
    Search,
    Clear,
    Pause,
    Refresh,
    Interval(u64),
    Copy(CopyKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TableOp {
    Mine,
    HideSystem,
    Freeze,
    Pin,
    Deselect,
    ShiftColumns(bool),
    ToggleOverview,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TaskOp {
    Row(usize),
    Expand(usize),
    AllBranches(bool),
    Column(Column),
    Sort(Column),
    View(View),
    MapCpu,
    Details,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SocketOp {
    Connection(usize),
    SocketGroup(usize),
    SortSocket(SocketColumn),
    GroupSockets,
    SocketPath,
    Proto(ProtoFilter),
    State(StateFilter),
    JumpSockets(ProcessKey),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PlotOp {
    Device(Device),
    CpuView(CpuView),
    GpuView(GpuView),
    GpuSort,
    Chart,
    AllCharts,
    CoreFilter(CoreKind),
    Kernel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DialogOp {
    Confirm,
    Cancel,
    Inspect,
    InspectTab(ProcessTab),
    JumpProcess(ProcessKey),
    Smart(String),
    Disconnect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ProcessOp {
    Action(Request),
    Affinity,
    CpuId(u32),
    AllCpus,
}

impl Cmd {
    pub(super) fn needs_snapshot(&self) -> bool {
        matches!(
            self,
            Cmd::Task(TaskOp::Row(_))
                | Cmd::Task(TaskOp::Expand(_))
                | Cmd::Socket(SocketOp::Connection(_))
                | Cmd::Socket(SocketOp::SocketGroup(_))
                | Cmd::Process(ProcessOp::Action(_))
                | Cmd::Dialog(DialogOp::Disconnect)
                | Cmd::Dialog(DialogOp::Inspect)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ExtraOp {
    Mini,
    Palette(usize),
    Settings,
    About(about::Op),
    Language(bool),
    Filter(management::Filter),
    CopyExecutable(String),
    Manage(crate::manager::Scope),
    ManageAction(crate::manager::Action, String),
}

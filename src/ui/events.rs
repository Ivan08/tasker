use tasker::lang::tr;
mod actions;
mod clipboard;
mod keyboard;
mod navigation;
mod pointer;
mod press;
mod search;
mod selection;
mod table;

use super::*;
use kbvm::syms as k;
impl App {
    pub(super) fn execute(&mut self, cmd: Cmd) {
        self.dirty = true;
        match cmd {
            Cmd::Nothing | Cmd::Scrollbar(_) => {}

            Cmd::Window(op) => self.window_command(op),
            Cmd::Control(op) => self.control_command(op),
            Cmd::Table(op) => self.table_command(op),
            Cmd::Task(op) => self.task_command(op),
            Cmd::Socket(op) => self.socket_command(op),
            Cmd::Plot(op) => self.plot_command(op),
            Cmd::Dialog(op) => self.dialog_command(op),
            Cmd::Process(op) => self.process_command(op),
        }
    }

    fn window_command(&mut self, command: WindowOp) {
        match command {
            WindowOp::Close => self.out.push(WindowCmd::Close),
            WindowOp::Drag => self.input.title_press = Some(self.input.pointer),
            WindowOp::Minimize => self.out.push(WindowCmd::Minimize),
            WindowOp::Maximize => self.out.push(WindowCmd::Maximize),
            WindowOp::Page(page) => self.go(page),
            WindowOp::Extra(op) => self.extra_command(op),
            WindowOp::Light => self.light = !self.light,
            WindowOp::Help => self.dialog = Some(Dialog::Info(InfoPage::Help)),
            WindowOp::Menu(kind) => {
                self.open_menu(kind, self.input.pointer.0, self.input.pointer.1)
            }
        }
    }
    fn control_command(&mut self, command: ControlOp) {
        match command {
            ControlOp::Search => {
                self.searching = true;
                self.caret = self.query().len();
                self.search_all = self.caret > 0;
            }
            ControlOp::Clear => self.clear_query(),
            ControlOp::Pause => {
                self.paused = !self.paused;
                if !self.paused {
                    self.refresh = true;
                }
            }
            ControlOp::Refresh => {
                self.refresh = true;
                self.views.services.reload = true;
            }
            ControlOp::Interval(v) => {
                self.interval = v;
                self.refresh = true;
            }
            ControlOp::Copy(kind) => self.copy(kind),
        }
    }
    fn dialog_command(&mut self, command: DialogOp) {
        match command {
            DialogOp::JumpProcess(key) => self.jump(key),
            DialogOp::Disconnect => {
                if let Some(c) = self.net.selected(&self.snap).filter(|c| c.can_disconnect()) {
                    self.dialog = Some(Dialog::Disconnect(c.clone()));
                } else {
                    self.notice(tr("Нужен установленный TCP-сокет"), true);
                }
            }
            DialogOp::Inspect => self.open_inspect(),
            DialogOp::Smart(id) => self.submit(Work::Smart(id), tr("Чтение журнала SMART…")),
            DialogOp::InspectTab(tab) => self.inspect_tab(tab, false),
            DialogOp::Confirm => self.confirm(),
            DialogOp::Cancel => {
                self.menu = None;
                if matches!(self.dialog.take(), Some(Dialog::Inspect(_))) {
                    self.sync_history_target();
                    self.refresh |= !self.paused;
                }
                self.scroll.remove(&Scroll::Inspect);
            }
        }
    }
    fn process_command(&mut self, command: ProcessOp) {
        match command {
            ProcessOp::Action(request) => self.ask_action(request),
            ProcessOp::Affinity => self.set_affinity(),
            ProcessOp::CpuId(cpu) => {
                if let Some(Dialog::Affinity { selected, .. }) = &mut self.dialog
                    && !selected.remove(&cpu)
                {
                    selected.insert(cpu);
                }
            }
            ProcessOp::AllCpus => {
                if let Some(Dialog::Affinity { selected, .. }) = &mut self.dialog {
                    if selected.len() == self.snap.system.cores.len() {
                        selected.clear();
                    } else {
                        *selected = self.snap.system.cores.iter().map(|c| c.id).collect();
                    }
                }
            }
        }
    }
    fn plot_command(&mut self, command: PlotOp) {
        match command {
            PlotOp::AllCharts => {
                self.views.all_charts = !self.views.all_charts;
                self.scroll.remove(&Scroll::Performance);
                self.refresh = !self.paused;
            }
            PlotOp::GpuView(view) => {
                self.views.gpu_view = view;
                self.refresh |= view == GpuView::Processes && !self.paused;
                self.scroll.remove(&Scroll::Performance);
            }
            PlotOp::GpuSort => {
                self.views.gpu_by_load = !self.views.gpu_by_load;
                self.scroll.remove(&Scroll::Performance);
            }
            PlotOp::CpuView(view) => self.set_cpu_view(view),
            PlotOp::CoreFilter(kind) => self.filter_cores(kind),
            PlotOp::Chart => self.switch_plot(),
            PlotOp::Device(dev) => self.select_device(dev),
            PlotOp::Kernel => self.views.kernel = !self.views.kernel,
        }
    }
    fn filter_cores(&mut self, kind: CoreKind) {
        self.views.core_filter = if self.views.core_filter == kind {
            CoreKind::Unknown
        } else {
            kind
        };
        self.scroll.remove(&Scroll::Performance);
    }

    fn set_cpu_view(&mut self, view: CpuView) {
        self.views.cpu_view = view;
        self.scroll.remove(&Scroll::Performance);
    }

    fn switch_plot(&mut self) {
        if self.history.selected == Device::Cpu && self.views.cpu_view != CpuView::Sensors {
            self.set_cpu_view(if self.views.cpu_view == CpuView::Overview {
                CpuView::Cores
            } else {
                CpuView::Overview
            });
        }
    }
}

impl App {
    fn extra_command(&mut self, op: ExtraOp) {
        match op {
            ExtraOp::Mini => self.launch_mini(),
            ExtraOp::Palette(n) => self.palette(n),
            ExtraOp::Settings => self.dialog = Some(Dialog::Settings),
            ExtraOp::About(op) => self.about_command(op),
            ExtraOp::Language(en) => {
                tasker::lang::set(en);
                self.rebuild();
            }
            ExtraOp::Filter(filter) => {
                self.views.services.filter = filter;
                self.scroll.remove(&Scroll::Services);
            }
            ExtraOp::CopyExecutable(path) => {
                self.out.push(WindowCmd::Copy(path));
                self.notice(tr("Скопировано в буфер обмена"), false);
            }
            ExtraOp::Manage(scope) => self.switch_scope(scope),
            ExtraOp::ManageAction(action, id) => self.manage_action(action, id),
        }
    }
}

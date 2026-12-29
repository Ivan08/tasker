use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn navigation(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;

        let right = match self.page {
            Page::Services => r.right(),
            Page::Processes => self.process_tools(c, r),
            Page::Connections => self.connection_tools(c, r),
            Page::Performance => self.performance_tools(c, r),
        };
        let width: i32 = page_names()
            .iter()
            .map(|(_, title, _)| c.measure(title, 14, true) + 52)
            .sum();
        let x = self.page_tabs(c, r, right - r.x < width);
        if right > x {
            self.hit(
                rect(x, r.y, right - x, r.h),
                Cmd::Window(WindowOp::Drag),
                "",
            );
        }
        c.fill(rect(r.x, r.bottom(), r.w, 1), t.border);
    }

    fn page_tabs(&mut self, c: &mut Canvas, r: Rect, compact: bool) -> i32 {
        let mut x = r.x + 2;
        for (idx, (page, title, icon)) in page_names().into_iter().enumerate() {
            let active = self.page == page;
            let label = if !compact || active { title } else { "" };
            let w = if label.is_empty() {
                40
            } else {
                c.measure(label, 14, true) + 40
            };
            let b = rect(x, r.y + 2, w, r.h - 4);
            let hot = self.hit(
                b,
                Cmd::Window(WindowOp::Page(page)),
                format!("{title} · Ctrl+{}", idx + 1),
            );
            self.tab_label(c, b, (icon, label), (active, hot));
            x += w + if compact { 2 } else { 12 };
        }
        x
    }
    fn tab_label(
        &self,
        c: &mut Canvas,
        b: Rect,
        (icon, label): (Icon, &str),
        (active, hot): (bool, bool),
    ) {
        let t = c.t;
        let (x, w) = (b.x, b.w);
        if hot && !active {
            c.round(b.inset(1, 3), 7, t.hover);
        }
        let color = if active {
            t.accent
        } else if hot {
            t.text
        } else {
            t.muted
        };
        c.icon(icon, rect(x + 8, b.mid() - 9, 18, 18), color);
        c.strong(
            rect(x + 33, b.y, b.w - 33, b.h),
            label,
            14,
            if active { t.text } else { color },
        );
        if active {
            c.round(rect(x + 6, b.bottom() - 1, w - 12, 3), 2, t.accent);
        }
    }
    fn process_tools(&mut self, c: &mut Canvas, r: Rect) -> i32 {
        let mut right = r.right();
        let details = if r.w >= 970 {
            self.views.details
        } else {
            self.views.drawer
        };
        right -= 34;
        self.tool(
            c,
            rect(right, r.mid() - 16, 34, 32),
            Icon::Details,
            Control::new(
                tr("Сведения о системе или процессе"),
                Cmd::Task(TaskOp::Details),
            )
            .active(details),
        );
        right -= 38;
        self.tool(
            c,
            rect(right, r.mid() - 16, 34, 32),
            Icon::Columns,
            Control::new(
                tr("Выбрать столбцы"),
                Cmd::Window(WindowOp::Menu(MenuKind::Columns)),
            ),
        );
        right -= 38;
        self.tool(
            c,
            rect(right, r.mid() - 16, 34, 32),
            Icon::User,
            Control::new(tr("Только мои процессы"), Cmd::Table(TableOp::Mine))
                .active(self.tasks.mine),
        );
        right -= 12;
        self.task_modes(c, r, right)
    }
    fn task_modes(&mut self, c: &mut Canvas, r: Rect, mut right: i32) -> i32 {
        let t = c.t;
        if self.tasks.view == View::Map {
            right -= 84;
            self.button(
                c,
                rect(right, r.mid() - 15, 78, 30),
                Control::new(
                    if self.tasks.map_cpu {
                        "CPU"
                    } else {
                        tr("Память")
                    },
                    Cmd::Task(TaskOp::MapCpu),
                )
                .active(true),
            );
        }
        let modes = [
            (View::List, Icon::List, tr("Список")),
            (View::Apps, Icon::Grid, tr("Приложения")),
            (View::Tree, Icon::Tree, tr("Дерево")),
            (View::Map, Icon::Map, tr("Распределение")),
            (View::Users, Icon::Users, tr("Группировать по владельцу")),
        ];
        let width = modes.len() as i32 * 35 + 4;
        right -= width;
        c.panel(rect(right, r.mid() - 17, width, 34), 8, t.surface, t.border);
        for (idx, (mode, icon, label)) in modes.into_iter().enumerate() {
            self.tool(
                c,
                rect(right + 3 + idx as i32 * 35, r.mid() - 14, 33, 28),
                icon,
                Control::new(label, Cmd::Task(TaskOp::View(mode))).active(self.tasks.view == mode),
            );
        }
        right
    }
    fn connection_tools(&mut self, c: &mut Canvas, r: Rect) -> i32 {
        let mut right = r.right();
        right -= 34;
        self.tool(
            c,
            rect(right, r.mid() - 16, 34, 32),
            Icon::Folder,
            Control::new(
                tr("Путь к процессу, который держит порт"),
                Cmd::Socket(SocketOp::SocketPath),
            )
            .active(self.net.show_path),
        );
        right -= 40;
        self.tool(
            c,
            rect(right, r.mid() - 16, 34, 32),
            Icon::User,
            Control::new(tr("Только мои подключения"), Cmd::Table(TableOp::Mine))
                .active(self.net.mine),
        );
        right -= 40;
        self.tool(
            c,
            rect(right, r.mid() - 16, 34, 32),
            Icon::Grid,
            Control::new(
                tr("Группировать по приложению"),
                Cmd::Socket(SocketOp::GroupSockets),
            )
            .active(self.net.grouped),
        );
        self.connection_filters(c, r, right)
    }
    fn connection_filters(&mut self, c: &mut Canvas, r: Rect, mut right: i32) -> i32 {
        let width = if r.w >= 940 { 148 } else { 133 };
        right -= width + 7;
        self.dropdown(
            c,
            rect(right, r.mid() - 16, width, 32),
            Control::new(
                self.net.state.label(),
                Cmd::Window(WindowOp::Menu(MenuKind::State)),
            )
            .active(self.net.state != StateFilter::All),
        );
        right -= width + 7;
        self.dropdown(
            c,
            rect(right, r.mid() - 16, width, 32),
            Control::new(
                self.net.protocol.label(),
                Cmd::Window(WindowOp::Menu(MenuKind::Protocol)),
            )
            .active(self.net.protocol != ProtoFilter::All),
        );
        right
    }
    fn chart_toggle(&mut self, c: &mut Canvas, r: Rect) -> i32 {
        let mut right = r.right();
        if r.w >= 910 || self.views.all_charts {
            right -= 134;
            self.button(
                c,
                rect(right + 6, r.mid() - 16, 128, 32),
                Control::new(
                    if self.views.all_charts {
                        tr("К устройству")
                    } else {
                        tr("Все графики")
                    },
                    Cmd::Plot(PlotOp::AllCharts),
                )
                .active(self.views.all_charts),
            );
        } else {
            right -= 39;
            self.tool(
                c,
                rect(right + 4, r.mid() - 16, 34, 32),
                Icon::Grid,
                Control::new(tr("Все графики"), Cmd::Plot(PlotOp::AllCharts)),
            );
        }
        right
    }
    fn performance_tools(&mut self, c: &mut Canvas, r: Rect) -> i32 {
        let mut right = self.chart_toggle(c, r);
        if self.views.all_charts {
            return right;
        }
        match &self.history.selected {
            Device::Cpu => right = self.cpu_modes(c, r, right),
            Device::Gpu(_) => right = self.gpu_modes(c, r, right),
            Device::Disk(id) if id.starts_with("nvme") => {
                right -= 108;
                self.button(
                    c,
                    rect(right, r.mid() - 16, 101, 32),
                    Control::new("SMART", Cmd::Dialog(DialogOp::Smart(id.clone()))),
                );
            }
            _ => {}
        }
        if r.w < 950 {
            right -= 48;
            self.tool(
                c,
                rect(right, r.mid() - 16, 36, 32),
                Icon::List,
                Control::new(
                    tr("Устройства"),
                    Cmd::Window(WindowOp::Menu(MenuKind::Device)),
                ),
            );
        }
        right
    }
    fn cpu_modes(&mut self, c: &mut Canvas, r: Rect, mut right: i32) -> i32 {
        right -= 40;
        if self.views.cpu_view != CpuView::Sensors {
            self.tool(
                c,
                rect(right + 4, r.mid() - 16, 34, 32),
                Icon::Activity,
                Control::new(tr("Показывать время ядра ОС"), Cmd::Plot(PlotOp::Kernel))
                    .active(self.views.kernel),
            );
        }
        for (view, label, width) in [
            (CpuView::Sensors, tr("Датчики"), 94),
            (CpuView::Cores, tr("По ядрам"), 99),
            (CpuView::Overview, tr("Обзор"), 81),
        ] {
            right -= width;
            self.button(
                c,
                rect(right, r.mid() - 16, width - 6, 32),
                Control::new(label, Cmd::Plot(PlotOp::CpuView(view)))
                    .active(self.views.cpu_view == view),
            );
        }
        right
    }
    fn gpu_modes(&mut self, c: &mut Canvas, r: Rect, mut right: i32) -> i32 {
        for (view, label, width) in [
            (GpuView::Processes, tr("Процессы"), 105),
            (GpuView::Sensors, tr("Датчики"), 95),
            (GpuView::Overview, tr("Обзор"), 83),
        ] {
            right -= width;
            self.button(
                c,
                rect(right, r.mid() - 16, width - 6, 32),
                Control::new(label, Cmd::Plot(PlotOp::GpuView(view)))
                    .active(self.views.gpu_view == view),
            );
        }
        right
    }
}

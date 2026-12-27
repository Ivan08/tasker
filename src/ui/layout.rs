use super::*;

pub(super) fn interval(ms: u64) -> String {
    if ms == 500 {
        "0,5 с".into()
    } else {
        format!("{} с", ms / 1000)
    }
}

impl App {
    pub(super) fn tool(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        icon: Icon,
        action: Cmd,
        tip: &str,
        active: bool,
    ) {
        let t = c.t;
        let hot = self.hit(r, action, tip);
        if active || hot {
            c.round(r, 6, if active { t.active } else { t.hover });
        }
        let sz = if r.h >= 30 { 18 } else { 16 };
        c.icon(
            icon,
            rect(r.cx() - sz / 2, r.mid() - sz / 2, sz, sz),
            if active {
                t.accent
            } else if hot {
                t.text
            } else {
                t.label
            },
        );
    }
    pub(super) fn button(&mut self, c: &mut Canvas, r: Rect, label: &str, cmd: Cmd, active: bool) {
        let t = c.t;
        let hot = self.hit(r, cmd, "");
        c.panel(
            r,
            6,
            if active {
                t.active
            } else if hot {
                t.hover
            } else {
                t.raised
            },
            if active {
                mix(t.accent, t.active, 0.65)
            } else {
                t.border
            },
        );
        c.center(
            r.inset(6, 0),
            label,
            13,
            if active { t.accent } else { t.text },
        );
    }
    fn dropdown(&mut self, c: &mut Canvas, r: Rect, label: &str, cmd: Cmd, active: bool) {
        let t = c.t;
        let hot = self.hit(r, cmd, "");
        c.panel(
            r,
            7,
            if active {
                t.active
            } else if hot {
                t.hover
            } else {
                t.surface
            },
            t.border,
        );
        c.left(
            rect(r.x + 10, r.y, r.w - 32, r.h),
            label,
            13,
            if active { t.accent } else { t.label },
        );
        c.icon(
            Icon::Down,
            rect(r.right() - 23, r.mid() - 7, 14, 14),
            t.muted,
        );
    }

    pub(super) fn render(&mut self, c: &mut Canvas) {
        let t = c.t;
        let r = c.size;
        let pad = if r.w < 980 { 10 } else { 16 };
        // Most of the window will be covered by opaque panels. Clear only
        // chrome, margins and gaps instead of writing every pixel twice.
        if self.page == Page::Performance && self.views.all_charts {
            c.fill(r, t.bg);
        } else {
            c.fill(r.with_y(0, 120), t.bg);
            c.fill(r.with_y(r.bottom() - 49, 49), t.bg);
            c.fill(r.with_x(0, pad + 12), t.bg);
            c.fill(r.with_x(r.right() - pad - 12, pad + 12), t.bg);
        }
        let chrome = rect(0, 0, r.w, 55);
        self.titlebar(c, chrome, pad);
        let nav = rect(pad, 55, r.w - 2 * pad, 46);
        self.navigation(c, nav);
        let mut area = rect(
            pad,
            nav.bottom() + 6,
            r.w - pad * 2,
            r.h - nav.bottom() - 6 - 35,
        );
        if !self.ready || self.snap.page != self.page {
            c.panel(area, 10, t.surface, t.border);
            c.center(area, "Чтение системных данных…", 15, t.muted);
        } else {
            match self.page {
                Page::Processes => {
                    if self.views.overview && area.h >= 438 {
                        let h = if area.h >= 600 { 135 } else { 111 };
                        c.fill(area.with_y(area.y + h - 12, 36), t.bg);
                        self.summary(c, area.with_y(area.y, h));
                        area.y += h + 12;
                        area.h -= h + 12;
                    }
                    self.processes(c, area);
                }
                Page::Performance => self.performance(c, area),
                Page::Connections => self.connections(c, area),
            }
        }
        self.status(c, rect(pad, r.h - 34, r.w - 2 * pad, 34));
        if !self.maximized {
            for edge in [
                rect(0, 0, r.w, 1),
                rect(0, 0, 1, r.h),
                rect(0, r.bottom() - 1, r.w, 1),
                rect(r.right() - 1, 0, 1, r.h),
            ] {
                c.fill(edge, t.border);
            }
        }
    }

    fn titlebar(&mut self, c: &mut Canvas, r: Rect, pad: i32) {
        let t = c.t;
        self.hit(r, Cmd::Window(WindowOp::Drag), "");
        c.icon(Icon::Mark, rect(pad + 3, r.mid() - 14, 28, 28), 0);
        c.strong(rect(pad + 41, 0, 106, 54), "Tasker", 19, t.text);
        let mut x = r.right() - 6;
        for (cmd, icon, tip) in [
            (Cmd::Window(WindowOp::Close), Icon::Close, "Закрыть"),
            (
                Cmd::Window(WindowOp::Maximize),
                if self.maximized {
                    Icon::Restore
                } else {
                    Icon::Maximize
                },
                "Развернуть или восстановить",
            ),
            (Cmd::Window(WindowOp::Minimize), Icon::Minimize, "Свернуть"),
        ] {
            x -= 38;
            let area = rect(x, 7, 38, 38);
            let close = cmd == Cmd::Window(WindowOp::Close);
            let hot = self.hit(area, cmd, tip);
            if hot {
                c.round(area, 6, if close { 0xcf394e } else { t.hover });
            }
            c.icon(
                icon,
                rect(area.cx() - 8, area.mid() - 8, 16, 16),
                if close && hot { 0xffffff } else { t.label },
            );
        }
        x -= 10;
        c.fill(rect(x, r.mid() - 10, 1, 20), t.border);
        x -= 45;
        self.tool(
            c,
            rect(x, 10, 34, 34),
            Icon::More,
            Cmd::Window(WindowOp::Menu(MenuKind::Options)),
            "Вид и горячие клавиши",
            false,
        );
        if r.w > 980 {
            x -= 36;
            self.tool(
                c,
                rect(x, 10, 34, 34),
                if self.light { Icon::Moon } else { Icon::Sun },
                Cmd::Window(WindowOp::Light),
                "Сменить тему",
                false,
            );
        }
        x -= 44;
        let toggle = rect(x, 10, 34, 34);
        self.tool(
            c,
            toggle,
            if self.paused { Icon::Play } else { Icon::Pause },
            Cmd::Control(ControlOp::Pause),
            if self.paused {
                "Продолжить обновление · Пробел"
            } else {
                "Пауза · Пробел"
            },
            self.paused,
        );
        let w = if self.paused { 92 } else { 82 };
        x -= w;
        let live = rect(x, 10, w, 34);
        let hot = self.hit(
            live,
            Cmd::Window(WindowOp::Menu(MenuKind::Interval)),
            "Интервал обновления",
        );
        if hot {
            c.round(live, 6, t.hover);
        }
        c.dot(
            live.x + 12,
            live.mid(),
            3.4,
            if self.paused { t.orange } else { t.green },
        );
        let text = if self.paused {
            "Пауза".into()
        } else {
            interval(self.interval)
        };
        c.center(rect(live.x + 18, 10, w - 38, 34), &text, 13, t.label);
        c.icon(
            Icon::Down,
            rect(live.right() - 21, live.mid() - 7, 14, 14),
            t.muted,
        );
        let w = (r.w * 35 / 100).min(470).min(x - 177);
        let search = rect((r.cx() - w / 2).min(x - w - 16).max(134), 10, w, 35);
        self.search_box(c, search);
    }

    fn search_box(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        self.hit(r, Cmd::Control(ControlOp::Search), "Поиск · Ctrl+F");
        let filtered = !self.query().is_empty();
        c.panel(
            r,
            8,
            t.surface,
            if self.searching || filtered {
                t.accent
            } else if r.contains(self.input.pointer) {
                t.subtle
            } else {
                t.border
            },
        );
        c.icon(
            if filtered { Icon::Filter } else { Icon::Search },
            rect(r.x + 11, r.mid() - 9, 18, 18),
            if self.searching || filtered {
                t.accent
            } else {
                t.muted
            },
        );
        let hint = match self.page {
            Page::Processes => "Поиск по имени, PID, пути или владельцу",
            Page::Connections => "Порт, IP-адрес, PID или процесс",
            Page::Performance => "Поиск устройств",
        };
        let empty = self.query().is_empty();
        let badge = empty && !self.searching && r.w > 330;
        let text = rect(r.x + 37, r.y, r.w - if badge { 104 } else { 71 }, r.h);
        if empty {
            c.left(text, hint, 13, t.muted);
            if badge {
                let b = rect(r.right() - 59, r.mid() - 10, 50, 21);
                c.panel(b, 5, t.raised, t.border);
                c.center(b, "Ctrl F", 11, t.muted);
            }
        } else {
            self.tool(
                c,
                rect(r.right() - 30, r.mid() - 13, 26, 26),
                Icon::Close,
                Cmd::Control(ControlOp::Clear),
                "Очистить · Esc",
                false,
            );
        }
        let query = self.query();
        let caret = query.floor_char_boundary(self.caret.min(query.len()));
        let mut start = caret;
        let mut advance = 0.;
        for (i, ch) in query[..caret].char_indices().rev() {
            let w = c.advance(ch, 13);
            if advance + w + 4. > text.w as f32 {
                break;
            }
            advance += w;
            start = i;
        }
        let caret_x = advance.round() as i32;
        if self.searching && self.search_all && !empty {
            let width = c.measure(&query[start..], 13, false);
            c.fill(
                rect(text.x - 1, text.mid() - 10, width.min(text.w) + 2, 21),
                t.active,
            );
        }
        c.left(text, &query[start..], 13, t.text);
        if self.searching && !self.search_all {
            c.fill(rect(text.x + caret_x, text.mid() - 8, 1, 17), t.accent);
        }
        self.search_start = start;
    }

    fn navigation(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        let mut right = r.right();
        match self.page {
            Page::Processes => {
                right -= 34;
                self.tool(
                    c,
                    rect(right, r.mid() - 16, 34, 32),
                    Icon::Details,
                    Cmd::Task(TaskOp::Details),
                    "Сведения о системе или процессе",
                    if r.w >= 970 {
                        self.views.details
                    } else {
                        self.views.drawer
                    },
                );
                right -= 38;
                self.tool(
                    c,
                    rect(right, r.mid() - 16, 34, 32),
                    Icon::Columns,
                    Cmd::Window(WindowOp::Menu(MenuKind::Columns)),
                    "Выбрать столбцы",
                    false,
                );
                right -= 38;
                self.tool(
                    c,
                    rect(right, r.mid() - 16, 34, 32),
                    Icon::User,
                    Cmd::Table(TableOp::Mine),
                    "Только мои процессы",
                    self.tasks.mine,
                );
                right -= 12;
                if self.tasks.view == View::Map {
                    right -= 84;
                    self.button(
                        c,
                        rect(right, r.mid() - 15, 78, 30),
                        if self.tasks.map_cpu {
                            "CPU"
                        } else {
                            "Память"
                        },
                        Cmd::Task(TaskOp::MapCpu),
                        true,
                    );
                }
                let modes = [
                    (View::List, Icon::List, "Список"),
                    (View::Apps, Icon::Grid, "Приложения"),
                    (View::Tree, Icon::Tree, "Дерево"),
                    (View::Map, Icon::Map, "Распределение"),
                    (View::Users, Icon::Users, "Группировать по владельцу"),
                ];
                let width = modes.len() as i32 * 35 + 4;
                right -= width;
                c.panel(rect(right, r.mid() - 17, width, 34), 8, t.surface, t.border);
                for (idx, (mode, icon, label)) in modes.into_iter().enumerate() {
                    self.tool(
                        c,
                        rect(right + 3 + idx as i32 * 35, r.mid() - 14, 33, 28),
                        icon,
                        Cmd::Task(TaskOp::View(mode)),
                        label,
                        self.tasks.view == mode,
                    );
                }
            }
            Page::Connections => {
                right -= 34;
                self.tool(
                    c,
                    rect(right, r.mid() - 16, 34, 32),
                    Icon::Folder,
                    Cmd::Socket(SocketOp::SocketPath),
                    "Путь к процессу, который держит порт",
                    self.net.show_path,
                );
                right -= 40;
                self.tool(
                    c,
                    rect(right, r.mid() - 16, 34, 32),
                    Icon::User,
                    Cmd::Table(TableOp::Mine),
                    "Только мои подключения",
                    self.net.mine,
                );
                right -= 40;
                self.tool(
                    c,
                    rect(right, r.mid() - 16, 34, 32),
                    Icon::Grid,
                    Cmd::Socket(SocketOp::GroupSockets),
                    "Группировать по приложению",
                    self.net.grouped,
                );
                let width = if r.w >= 940 { 148 } else { 133 };
                right -= width + 7;
                self.dropdown(
                    c,
                    rect(right, r.mid() - 16, width, 32),
                    self.net.state.label(),
                    Cmd::Window(WindowOp::Menu(MenuKind::State)),
                    self.net.state != StateFilter::All,
                );
                right -= width + 7;
                self.dropdown(
                    c,
                    rect(right, r.mid() - 16, width, 32),
                    self.net.protocol.label(),
                    Cmd::Window(WindowOp::Menu(MenuKind::Protocol)),
                    self.net.protocol != ProtoFilter::All,
                );
            }
            Page::Performance => {
                if r.w >= 910 || self.views.all_charts {
                    right -= 134;
                    self.button(
                        c,
                        rect(right + 6, r.mid() - 16, 128, 32),
                        if self.views.all_charts {
                            "К устройству"
                        } else {
                            "Все графики"
                        },
                        Cmd::Plot(PlotOp::AllCharts),
                        self.views.all_charts,
                    );
                } else {
                    right -= 39;
                    self.tool(
                        c,
                        rect(right + 4, r.mid() - 16, 34, 32),
                        Icon::Grid,
                        Cmd::Plot(PlotOp::AllCharts),
                        "Все графики",
                        false,
                    );
                }
                if !self.views.all_charts {
                    if self.history.selected == Device::Cpu {
                        if self.views.cpu_view != CpuView::Sensors {
                            right -= 40;
                            self.tool(
                                c,
                                rect(right + 4, r.mid() - 16, 34, 32),
                                Icon::Activity,
                                Cmd::Plot(PlotOp::Kernel),
                                "Показывать время ядра ОС",
                                self.views.kernel,
                            );
                        } else {
                            right -= 40;
                        }
                        for (view, label, width) in [
                            (CpuView::Sensors, "Датчики", 94),
                            (CpuView::Cores, "По ядрам", 99),
                            (CpuView::Overview, "Обзор", 81),
                        ] {
                            right -= width;
                            self.button(
                                c,
                                rect(right, r.mid() - 16, width - 6, 32),
                                label,
                                Cmd::Plot(PlotOp::CpuView(view)),
                                self.views.cpu_view == view,
                            );
                        }
                    }
                    if let Device::Disk(id) = &self.history.selected
                        && id.starts_with("nvme")
                    {
                        right -= 108;
                        self.button(
                            c,
                            rect(right, r.mid() - 16, 101, 32),
                            "SMART",
                            Cmd::Dialog(DialogOp::Smart(id.clone())),
                            false,
                        );
                    }
                    if matches!(self.history.selected, Device::Gpu(_)) {
                        for (view, label, width) in [
                            (GpuView::Processes, "Процессы", 105),
                            (GpuView::Sensors, "Датчики", 95),
                            (GpuView::Overview, "Обзор", 83),
                        ] {
                            right -= width;
                            self.button(
                                c,
                                rect(right, r.mid() - 16, width - 6, 32),
                                label,
                                Cmd::Plot(PlotOp::GpuView(view)),
                                self.views.gpu_view == view,
                            );
                        }
                    }
                    if r.w < 950 {
                        right -= 48;
                        self.tool(
                            c,
                            rect(right, r.mid() - 16, 36, 32),
                            Icon::List,
                            Cmd::Window(WindowOp::Menu(MenuKind::Device)),
                            "Устройства",
                            false,
                        );
                    }
                }
            }
        }
        let compact = right - r.x < 502;
        let mut x = r.x + 2;
        for (idx, (page, title, icon)) in PAGE_NAMES.into_iter().enumerate() {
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
            c.icon(icon, rect(x + 8, r.mid() - 9, 18, 18), color);
            c.strong(
                rect(x + 33, b.y, b.w - 33, b.h),
                label,
                14,
                if active { t.text } else { color },
            );
            if active {
                c.round(rect(x + 6, r.bottom() - 3, w - 12, 3), 2, t.accent);
            }
            x += w + if compact { 2 } else { 12 };
        }
        if right > x {
            self.hit(
                rect(x, r.y, right - x, r.h),
                Cmd::Window(WindowOp::Drag),
                "",
            );
        }
        c.fill(rect(r.x, r.bottom(), r.w, 1), t.border);
    }

    fn status(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        let s = &self.snap.system;
        let mut x = r.x + 4;
        let text = if let Some(w) = &self.snap.warning {
            w.clone()
        } else {
            format!(
                "Процессов  {}     ·     Потоков  {}     ·     Время работы  {}",
                compact_count(s.processes as u64),
                compact_count(s.threads),
                uptime(s.uptime)
            )
        };
        let end = if r.w > 850 {
            r.right() - 290
        } else {
            r.right() - 150
        };
        c.left(
            rect(x, r.y, end - x, r.h),
            &text,
            12,
            if self.snap.warning.is_some() {
                t.orange
            } else {
                t.muted
            },
        );
        let user = if linux::current_uid() == 0 {
            "root"
        } else {
            "Пользователь"
        };
        x = r.right() - 122;
        c.icon(Icon::User, rect(x, r.mid() - 7, 15, 15), t.muted);
        c.left(rect(x + 21, r.y, 102, r.h), user, 12, t.muted);
        if r.w > 850 {
            let state = if self.paused {
                "Пауза"
            } else if self.frozen {
                "Порядок фиксирован"
            } else {
                "Обновляется"
            };
            let width = c.measure(state, 12, false);
            c.right(rect(x - 168, r.y, 141, r.h), state, 12, t.muted);
            c.dot(
                x - width - 37,
                r.mid(),
                3.,
                if self.paused || self.frozen {
                    t.orange
                } else {
                    t.green
                },
            );
            c.fill(rect(x - 13, r.mid() - 7, 1, 14), t.border);
        }
    }
}

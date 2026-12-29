use super::*;
use tasker::lang::tr;

impl App {
    pub(in crate::ui) fn open_menu(&mut self, kind: MenuKind, x: i32, y: i32) {
        let (width, items) = self.menu_content(kind);
        if !items.is_empty() {
            self.scroll.remove(&Scroll::Popup);
            self.menu = Some(Menu {
                items,
                x,
                y,
                width,
                focus: None,
            });
            self.dirty = true;
        }
    }

    fn menu_content(&self, kind: MenuKind) -> (i32, Vec<Item>) {
        use MenuKind::*;

        match kind {
            Interval => (187, self.interval_menu_items()),
            Options => self.options_menu(),
            Task => (277, self.task_menu()),
            Priority => (247, self.priority_menu()),
            Socket => (264, self.socket_menu()),
            Copy => (247, copy_items()),
            Columns | View | Palette => self.task_settings(kind),
            Protocol | State => (247, self.socket_filters(kind)),
            Device => (247, self.device_menu()),
        }
    }

    fn interval_menu_items(&self) -> Vec<Item> {
        let mut out: Vec<_> = INTERVALS
            .into_iter()
            .map(|n| {
                Item::new(
                    tasker::local_format!("Каждые {}", "Every {}", layout::interval(n)),
                    Cmd::Control(ControlOp::Interval(n)),
                )
                .checked(self.interval == n)
            })
            .collect();
        out.push(Item::sep());
        out.push(
            Item::new(tr("Обновить    F5"), Cmd::Control(ControlOp::Refresh)).icon(Icon::Refresh),
        );
        out.push(
            Item::new(
                if self.paused {
                    tr("Продолжить")
                } else {
                    tr("Пауза")
                },
                Cmd::Control(ControlOp::Pause),
            )
            .icon(if self.paused { Icon::Play } else { Icon::Pause }),
        );
        out
    }

    fn options_menu(&self) -> (i32, Vec<Item>) {
        let mut out = vec![
            Item::new(tr("Обновить    F5"), Cmd::Control(ControlOp::Refresh)).icon(Icon::Refresh),
            Item::new(
                if self.light {
                    tr("Тёмная тема")
                } else {
                    tr("Светлая тема")
                },
                Cmd::Window(WindowOp::Light),
            )
            .icon(if self.light { Icon::Moon } else { Icon::Sun }),
        ];
        self.more_options(&mut out);
        if self.page != Page::Performance {
            out.push(
                Item::new(tr("Фиксировать при наведении"), Cmd::Table(TableOp::Freeze))
                    .checked(self.views.pause_sort),
            );
        }
        if self.page == Page::Connections {
            out.push(
                Item::new(tr("Путь к процессу"), Cmd::Socket(SocketOp::SocketPath))
                    .checked(self.net.show_path),
            );
            out.push(
                Item::new(tr("Только с владельцем"), Cmd::Table(TableOp::HideSystem))
                    .checked(self.net.owned),
            );
        }
        if self.page == Page::Processes {
            self.process_options(&mut out);
        }
        out.push(Item::sep());
        out.push(
            Item::new(tr("Горячие клавиши   F1"), Cmd::Window(WindowOp::Help)).icon(Icon::Keyboard),
        );
        (297, out)
    }
    fn process_options(&self, out: &mut Vec<Item>) {
        out.push(
            Item::new(tr("Скрыть потоки ядра"), Cmd::Table(TableOp::HideSystem))
                .checked(self.tasks.hide_kernel),
        );
        out.push(
            Item::new(
                tr("Сводка с графиками"),
                Cmd::Table(TableOp::ToggleOverview),
            )
            .checked(self.views.overview),
        );
        out.push(
            Item::new(
                tr("Столбцы процессов"),
                Cmd::Window(WindowOp::Menu(MenuKind::Columns)),
            )
            .icon(Icon::Columns),
        );
        out.push(
            Item::new(
                tr("Вид процессов"),
                Cmd::Window(WindowOp::Menu(MenuKind::View)),
            )
            .icon(Icon::Grid),
        );
    }

    fn task_settings(&self, kind: MenuKind) -> (i32, Vec<Item>) {
        if kind == MenuKind::Palette {
            return (210, self.colors());
        }
        if kind == MenuKind::View {
            return (
                247,
                vec![
                    Item::new(tr("Список"), Cmd::Task(TaskOp::View(View::List))).icon(Icon::List),
                    Item::new(tr("Приложения"), Cmd::Task(TaskOp::View(View::Apps)))
                        .icon(Icon::Grid),
                    Item::new(tr("Дерево"), Cmd::Task(TaskOp::View(View::Tree))).icon(Icon::Tree),
                    Item::new(tr("Распределение"), Cmd::Task(TaskOp::View(View::Map)))
                        .icon(Icon::Map),
                    Item::new(tr("Пользователи"), Cmd::Task(TaskOp::View(View::Users)))
                        .icon(Icon::Users),
                ],
            );
        }
        let columns = Column::ALL
            .into_iter()
            .filter(|&v| v != Column::Name)
            .map(|col| {
                Item::new(col.label(), Cmd::Task(TaskOp::Column(col)))
                    .checked(self.tasks.columns.contains(&col))
            })
            .collect();
        (206, columns)
    }
    fn socket_filters(&self, kind: MenuKind) -> Vec<Item> {
        if kind == MenuKind::Protocol {
            ProtoFilter::ALL
                .into_iter()
                .map(|p| {
                    Item::new(p.label(), Cmd::Socket(SocketOp::Proto(p)))
                        .checked(p == self.net.protocol)
                })
                .collect()
        } else {
            StateFilter::ALL
                .into_iter()
                .map(|v| {
                    Item::new(v.label(), Cmd::Socket(SocketOp::State(v)))
                        .checked(v == self.net.state)
                })
                .collect()
        }
    }
    fn device_menu(&self) -> Vec<Item> {
        self.devices()
            .into_iter()
            .map(|(d, label)| {
                let active = d == self.history.selected;
                Item::new(label, Cmd::Plot(PlotOp::Device(d))).checked(active)
            })
            .collect()
    }
}

fn copy_items() -> Vec<Item> {
    vec![
        Item::new(
            tr("Строки    Ctrl+C"),
            Cmd::Control(ControlOp::Copy(CopyKind::Rows)),
        ),
        Item::new(tr("Имя"), Cmd::Control(ControlOp::Copy(CopyKind::Name))),
        Item::new("PID", Cmd::Control(ControlOp::Copy(CopyKind::Pid))),
        Item::new(
            tr("Путь к файлу"),
            Cmd::Control(ControlOp::Copy(CopyKind::Path)),
        ),
    ]
}

impl App {
    fn more_options(&self, out: &mut Vec<Item>) {
        out.extend([
            Item::new(
                tr("Цветовая схема"),
                Cmd::Window(WindowOp::Menu(MenuKind::Palette)),
            ),
            Item::new(
                if tasker::lang::english() {
                    "Language · Русский"
                } else {
                    "Язык · English"
                },
                Cmd::Window(WindowOp::Extra(ExtraOp::Language)),
            ),
            Item::new(
                tr("Мини-монитор"),
                Cmd::Window(WindowOp::Extra(ExtraOp::Mini)),
            ),
        ]);
        use crate::manager::Scope;
        for scope in [Scope::Startup, Scope::System, Scope::User] {
            out.push(Item::new(
                scope.label(),
                Cmd::Window(WindowOp::Extra(ExtraOp::Manage(scope))),
            ));
        }
    }
}

impl App {
    fn colors(&self) -> Vec<Item> {
        [
            "Цвет · Синий",
            "Цвет · Мята",
            "Цвет · Сирень",
            "Цвет · Янтарь",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            Item::new(tr(name), Cmd::Window(WindowOp::Extra(ExtraOp::Palette(i))))
                .checked(self.views.prefs.palette == i)
        })
        .collect()
    }
}

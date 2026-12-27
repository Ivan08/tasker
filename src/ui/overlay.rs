use super::*;

impl App {
    pub(super) fn open_menu(&mut self, kind: MenuKind, x: i32, y: i32) {
        use MenuKind::*;
        let item = Item::new;
        let mut width = 247;
        let items: Vec<_> = match kind {
            Interval => {
                width = 187;
                let mut out: Vec<_> = INTERVALS
                    .into_iter()
                    .map(|n| {
                        Item::new(
                            format!("Каждые {}", super::layout::interval(n)),
                            Cmd::Control(ControlOp::Interval(n)),
                        )
                        .checked(self.interval == n)
                    })
                    .collect();
                out.push(Item::sep());
                out.push(
                    item("Обновить    F5", Cmd::Control(ControlOp::Refresh)).icon(Icon::Refresh),
                );
                out.push(
                    item(
                        if self.paused {
                            "Продолжить"
                        } else {
                            "Пауза"
                        },
                        Cmd::Control(ControlOp::Pause),
                    )
                    .icon(if self.paused { Icon::Play } else { Icon::Pause }),
                );
                out
            }
            Options => {
                let mut out = vec![
                    item("Обновить    F5", Cmd::Control(ControlOp::Refresh)).icon(Icon::Refresh),
                    item(
                        if self.light {
                            "Тёмная тема"
                        } else {
                            "Светлая тема"
                        },
                        Cmd::Window(WindowOp::Light),
                    )
                    .icon(if self.light { Icon::Moon } else { Icon::Sun }),
                ];
                if self.page != Page::Performance {
                    width = 297;
                    out.push(
                        item("Фиксировать при наведении", Cmd::Table(TableOp::Freeze))
                            .checked(self.views.pause_sort),
                    );
                }
                if self.page == Page::Connections {
                    out.push(
                        item("Путь к процессу", Cmd::Socket(SocketOp::SocketPath))
                            .checked(self.net.show_path),
                    );
                    out.push(
                        item("Только с владельцем", Cmd::Table(TableOp::HideSystem))
                            .checked(self.net.owned),
                    );
                }
                if self.page == Page::Processes {
                    out.push(
                        item("Скрыть потоки ядра", Cmd::Table(TableOp::HideSystem))
                            .checked(self.tasks.hide_kernel),
                    );
                    out.push(
                        item("Сводка с графиками", Cmd::Table(TableOp::ToggleOverview))
                            .checked(self.views.overview),
                    );
                    out.push(
                        item("Столбцы процессов", Cmd::Window(WindowOp::Menu(Columns)))
                            .icon(Icon::Columns),
                    );
                    out.push(
                        item("Вид процессов", Cmd::Window(WindowOp::Menu(View))).icon(Icon::Grid),
                    );
                }
                out.push(Item::sep());
                out.push(
                    item("Горячие клавиши   F1", Cmd::Window(WindowOp::Help)).icon(Icon::Keyboard),
                );
                out
            }
            Task => {
                width = 277;
                let mut out = Vec::new();
                if let Some(key) = self.single_key() {
                    out.extend([
                        item("Подробнее    Enter", Cmd::Dialog(DialogOp::Inspect)).icon(Icon::Info),
                        item("Подключения", Cmd::Socket(SocketOp::JumpSockets(key)))
                            .icon(Icon::Network),
                    ]);
                }
                let pinned = self
                    .tasks
                    .selected
                    .iter()
                    .all(|k| self.tasks.pinned.contains(k));
                out.push(
                    item(
                        if pinned {
                            "Открепить"
                        } else {
                            "Закрепить вверху"
                        },
                        Cmd::Table(TableOp::Pin),
                    )
                    .icon(Icon::Target),
                );
                out.push(item("Скопировать", Cmd::Window(WindowOp::Menu(Copy))).icon(Icon::Copy));
                out.push(Item::sep());
                out.extend([
                    item("Изменить приоритет", Cmd::Window(WindowOp::Menu(Priority)))
                        .icon(Icon::Activity),
                    item("Назначить ядра", Cmd::Process(ProcessOp::Affinity)).icon(Icon::Cpu),
                    item(
                        "Приостановить",
                        Cmd::Process(ProcessOp::Action(Request::Stop)),
                    )
                    .icon(Icon::Pause),
                    item(
                        "Продолжить",
                        Cmd::Process(ProcessOp::Action(Request::Continue)),
                    )
                    .icon(Icon::Play),
                    Item::sep(),
                    item(
                        "Завершить    Delete",
                        Cmd::Process(ProcessOp::Action(Request::Terminate)),
                    )
                    .icon(Icon::Stop)
                    .danger(),
                ]);
                if self.single_key().is_some() {
                    out.push(
                        item(
                            "Завершить дерево",
                            Cmd::Process(ProcessOp::Action(Request::Tree)),
                        )
                        .icon(Icon::Tree)
                        .danger(),
                    );
                }
                out.push(
                    item(
                        "Завершить принудительно",
                        Cmd::Process(ProcessOp::Action(Request::Kill)),
                    )
                    .icon(Icon::Close)
                    .danger(),
                );
                out
            }
            Priority => {
                let nice = self
                    .single_key()
                    .and_then(|k| self.snap.process(k))
                    .map(|p| p.nice);
                [
                    (-15, "Очень высокий"),
                    (-5, "Высокий"),
                    (0, "Обычный"),
                    (5, "Пониженный"),
                    (10, "Низкий"),
                    (19, "Минимальный"),
                ]
                .into_iter()
                .map(|(n, label)| {
                    Item::new(
                        format!("{label}    nice {n}"),
                        Cmd::Process(ProcessOp::Action(Request::Nice(n))),
                    )
                    .checked(nice == Some(n))
                })
                .collect()
            }
            Socket => {
                width = 264;
                let Some(conn) = self.net.selected(&self.snap) else {
                    return;
                };
                let mut out: Vec<_> = conn
                    .owners
                    .iter()
                    .map(|&key| {
                        Item::new(
                            format!("К процессу   PID {}", key.pid),
                            Cmd::Dialog(DialogOp::JumpProcess(key)),
                        )
                        .icon(Icon::Tasks)
                    })
                    .collect();
                out.extend([
                    item(
                        if self.net.pinned.contains(&conn.id) {
                            "Открепить"
                        } else {
                            "Закрепить вверху"
                        },
                        Cmd::Table(TableOp::Pin),
                    )
                    .icon(Icon::Target),
                    item(
                        "Скопировать строку",
                        Cmd::Control(ControlOp::Copy(CopyKind::Rows)),
                    )
                    .icon(Icon::Copy),
                    item(
                        "Локальный адрес",
                        Cmd::Control(ControlOp::Copy(CopyKind::Local)),
                    )
                    .icon(Icon::Link),
                ]);
                if conn.owners.iter().any(|&key| {
                    self.snap
                        .process(key)
                        .is_some_and(|p| !p.identity.path.is_empty())
                }) {
                    out.push(
                        item(
                            "Скопировать путь",
                            Cmd::Control(ControlOp::Copy(CopyKind::Path)),
                        )
                        .icon(Icon::Folder),
                    );
                }
                if conn.id.remote.port() != 0 {
                    out.push(
                        item(
                            "Удалённый адрес",
                            Cmd::Control(ControlOp::Copy(CopyKind::Remote)),
                        )
                        .icon(Icon::Link),
                    );
                }
                if conn.can_disconnect() {
                    out.push(Item::sep());
                    out.push(
                        item("Разъединить TCP", Cmd::Dialog(DialogOp::Disconnect))
                            .icon(Icon::Stop)
                            .danger(),
                    );
                }
                out
            }
            Copy => vec![
                item(
                    "Строки    Ctrl+C",
                    Cmd::Control(ControlOp::Copy(CopyKind::Rows)),
                ),
                item("Имя", Cmd::Control(ControlOp::Copy(CopyKind::Name))),
                item("PID", Cmd::Control(ControlOp::Copy(CopyKind::Pid))),
                item(
                    "Путь к файлу",
                    Cmd::Control(ControlOp::Copy(CopyKind::Path)),
                ),
            ],
            View => vec![
                item("Список", Cmd::Task(TaskOp::View(super::View::List))).icon(Icon::List),
                item("Приложения", Cmd::Task(TaskOp::View(super::View::Apps))).icon(Icon::Grid),
                item("Дерево", Cmd::Task(TaskOp::View(super::View::Tree))).icon(Icon::Tree),
                item("Распределение", Cmd::Task(TaskOp::View(super::View::Map))).icon(Icon::Map),
                item("Пользователи", Cmd::Task(TaskOp::View(super::View::Users))).icon(Icon::Users),
            ],
            Columns => {
                width = 206;
                Column::ALL
                    .into_iter()
                    .filter(|&v| v != Column::Name)
                    .map(|col| {
                        item(col.label(), Cmd::Task(TaskOp::Column(col)))
                            .checked(self.tasks.columns.contains(&col))
                    })
                    .collect()
            }
            Protocol => ProtoFilter::ALL
                .into_iter()
                .map(|p| {
                    item(p.label(), Cmd::Socket(SocketOp::Proto(p))).checked(p == self.net.protocol)
                })
                .collect(),
            State => StateFilter::ALL
                .into_iter()
                .map(|v| {
                    item(v.label(), Cmd::Socket(SocketOp::State(v))).checked(v == self.net.state)
                })
                .collect(),
            Device => self
                .devices()
                .into_iter()
                .map(|(d, label)| {
                    let active = d == self.history.selected;
                    Item::new(label, Cmd::Plot(PlotOp::Device(d))).checked(active)
                })
                .collect(),
        };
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

    pub(super) fn overlays(&mut self, c: &mut Canvas) {
        if let Some(dialog) = self.dialog.take() {
            self.hits.clear();
            self.hit(self.size, Cmd::Dialog(DialogOp::Cancel), "");
            self.draw_dialog(c, &dialog);
            self.dialog = Some(dialog);
        }
        if let Some(menu) = self.menu.take() {
            self.hits.clear();
            self.hit(self.size, Cmd::Dialog(DialogOp::Cancel), "");
            self.popup(c, &menu);
            self.menu = Some(menu);
        }
        if let Some(notice) = &self.notice {
            let w = (c.measure(&notice.text, 13, true) + 42).min(c.size.w - 30);
            let area = rect(c.size.cx() - w / 2, c.size.bottom() - 90, w, 40);
            let col = if notice.error { c.t.red } else { c.t.green };
            c.motion.protect(c.physical(area));
            c.panel(area, 9, c.t.raised, mix(c.t.border, col, 0.6));
            c.dot(area.x + 15, area.mid(), 3., col);
            c.strong(
                rect(area.x + 26, area.y, area.w - 34, area.h),
                &notice.text,
                13,
                c.t.text,
            );
        } else if self.input.tooltip
            && let Some(h) = self.hovered().and_then(|idx| self.hits.get(idx))
            && !h.tip.is_empty()
        {
            let width = (c.measure(&h.tip, 12, false) + 20)
                .min(c.size.w - 16)
                .min(790);
            let x = (self.input.pointer.0 + 12).clamp(7, c.size.w - width - 7);
            let y = if self.input.pointer.1 + 60 < c.size.h {
                self.input.pointer.1 + 22
            } else {
                self.input.pointer.1 - 37
            };
            let area = rect(x, y, width, 29);
            c.motion.protect(c.physical(area));
            c.panel(area, 6, c.t.raised, c.t.subtle);
            c.left(area.inset(10, 0), &h.tip, 12, c.t.text);
        }
    }
    fn popup(&mut self, c: &mut Canvas, menu: &Menu) {
        let t = c.t;
        let h = menu.items.iter().map(Item::height).sum::<i32>();
        let height = (h + 12).min(self.size.h - 22);
        let x = menu.x.clamp(9, self.size.w - menu.width - 9);
        let y = menu.y.clamp(9, self.size.h - height - 9);
        let area = rect(x, y, menu.width, height);
        self.hit(area, Cmd::Nothing, "");
        c.motion.protect(c.physical(area.inset(-10, -10)));
        shadow(c, area);
        let b = area.inset(6, 6);
        let offset = self.scroll_range(Scroll::Popup, b, h, 32);
        let mut top = b.y - offset;
        for (i, item) in menu.items.iter().enumerate() {
            let row = b.with_y(top, item.height());
            top += row.h;
            if row.y < b.y || row.bottom() > b.bottom() {
                continue;
            }
            if item.label.is_empty() {
                c.fill(rect(row.x + 4, row.mid(), row.w - 8, 1), t.border);
                continue;
            }
            let hot = self.hit(row, item.cmd.clone(), "") || menu.focus == Some(i);
            let color = if item.danger {
                t.red
            } else if item.selected {
                t.accent
            } else {
                t.text
            };
            if hot {
                c.round(row, 5, t.hover);
            }
            if let Some(icon) = item.icon.or(if item.selected {
                Some(Icon::Check)
            } else {
                None
            }) {
                c.icon(icon, rect(row.x + 8, row.mid() - 8, 16, 16), color);
            }
            c.left(
                rect(row.x + 33, row.y, row.w - 47, row.h),
                &item.label,
                13,
                color,
            );
            if matches!(item.cmd, Cmd::Window(WindowOp::Menu(_))) {
                c.icon(
                    Icon::Right,
                    rect(row.right() - 22, row.mid() - 7, 14, 14),
                    t.muted,
                );
            }
        }
        self.scrollbar(c, Scroll::Popup);
    }

    fn draw_dialog(&mut self, c: &mut Canvas, dialog: &Dialog) {
        let t = c.t;
        let (w, h, title) = match dialog {
            Dialog::Waiting { title, .. } => (410, 134, title.as_str()),
            Dialog::Report { title, lines } => (618, 148 + lines.len() as i32 * 28, title.as_str()),
            Dialog::Inspect(d) => (932, 710, d.title.as_str()),
            Dialog::Action { title, .. } => (515, 236, title.as_str()),
            Dialog::Disconnect(_) => (530, 230, "Разъединить TCP"),
            Dialog::Affinity { .. } => (
                575,
                ((self.snap.system.cores.len() as i32 + 7) / 8) * 41 + 191,
                "Назначить ядра CPU",
            ),
            Dialog::Help => (600, 557, "Горячие клавиши"),
        };
        let w = w.min(self.size.w - 42);
        let h = h.min(self.size.h - 38);
        let area = rect(self.size.cx() - w / 2, self.size.mid() - h / 2, w, h);
        let r = area.inset(22, 0);
        self.hit(area, Cmd::Nothing, "");
        tint_around(
            c,
            self.size,
            area,
            0x030711,
            if c.t.light { 100 } else { 158 },
        );
        shadow(c, area);
        c.strong(rect(r.x, r.y + 12, r.w - 52, 35), title, 18, t.text);
        self.tool(
            c,
            rect(r.right() - 27, r.y + 14, 30, 30),
            Icon::Close,
            Control::new("Закрыть · Esc", Cmd::Dialog(DialogOp::Cancel)),
        );
        c.fill(rect(area.x + 1, r.y + 56, area.w - 2, 1), t.border);
        let body = rect(r.x, r.y + 69, r.w, r.h - 134);
        let mut button = "Применить";
        let mut destructive = false;
        match dialog {
            Dialog::Waiting { .. } => {
                c.left(
                    rect(r.x, r.y + 69, r.w, 30),
                    "Команда выполняется в фоновом потоке",
                    13,
                    t.muted,
                );
                return;
            }
            Dialog::Report { lines, .. } => {
                let step = 28;
                let start = self.scroll_range(
                    Scroll::Inspect,
                    body,
                    lines.len() as i32 * step + body.h % step,
                    step,
                ) / step;
                for (i, line) in lines
                    .iter()
                    .skip(start as usize)
                    .take((body.h / step) as usize)
                    .enumerate()
                {
                    let b = body.with_y(body.y + i as i32 * step, step);
                    if (i as i32 + start) % 2 == 0 {
                        c.round(b, 4, t.raised);
                    }
                    let b = b.inset(12, 0);
                    if let Some((key, value)) = line.split_once("    ") {
                        c.left(b, key, 13, t.label);
                        c.right(b, value, 13, t.text);
                    } else {
                        c.left(b, line, 13, t.label);
                    }
                    self.hit(b, Cmd::Nothing, line);
                }
                self.scrollbar(c, Scroll::Inspect);
                self.button(
                    c,
                    rect(r.right() - 248, r.bottom() - 54, 127, 33),
                    Control::new(
                        "Скопировать",
                        Cmd::Control(ControlOp::Copy(CopyKind::Inspect)),
                    ),
                );
                self.button(
                    c,
                    rect(r.right() - 111, r.bottom() - 54, 111, 33),
                    Control::new("Закрыть", Cmd::Dialog(DialogOp::Cancel)).active(true),
                );
                return;
            }
            Dialog::Action {
                description,
                action,
                ..
            } => {
                c.wrap(body, description, 14, t.label);
                button = match action {
                    Action::Kill | Action::Terminate => "Завершить",
                    Action::Suspend => "Приостановить",
                    Action::Resume => "Продолжить",
                    _ => "Применить",
                };
                destructive = matches!(action, Action::Kill | Action::Terminate | Action::Suspend);
            }
            Dialog::Disconnect(conn) => {
                let text = format!(
                    "{}    →    {}\nБудет закрыто только это соединение. Требуется право CAP_NET_ADMIN. Приложение может подключиться заново.",
                    conn.id.local, conn.id.remote
                );
                c.wrap(body, &text, 14, t.label);
                button = "Разъединить";
                destructive = true;
            }
            Dialog::Affinity { selected, .. } => {
                c.left(
                    body.with_y(body.y, 30),
                    "Настройка применяется ко всем потокам",
                    13,
                    t.label,
                );
                self.button(
                    c,
                    rect(body.right() - 125, body.y, 125, 30),
                    Control::new(
                        if selected.len() == self.snap.system.cores.len() {
                            "Снять все"
                        } else {
                            "Выбрать все"
                        },
                        Cmd::Process(ProcessOp::AllCpus),
                    ),
                );
                let grid = body.with_y(body.y + 42, body.h - 42);
                let cols = 8;
                let height = 41;
                let n = self.snap.system.cores.len() as i32;
                let first = self.scroll_range(
                    Scroll::Inspect,
                    grid,
                    (n + cols - 1) / cols * height + grid.h % height,
                    height,
                ) / height;
                for i in first * cols..((first + grid.h / height) * cols).min(n) {
                    let core = self.snap.system.cores[i as usize];
                    let cpu = core.id;
                    let label = if core.kind == CoreKind::Unknown {
                        cpu.to_string()
                    } else {
                        format!("{} {cpu}", core.kind.label())
                    };
                    let width = (grid.w - 7) / cols;
                    let cell = rect(
                        grid.x + i % cols * width,
                        grid.y + (i / cols - first) * height,
                        width - 6,
                        34,
                    );
                    self.button(
                        c,
                        cell,
                        Control::new(&label, Cmd::Process(ProcessOp::CpuId(cpu)))
                            .active(selected.contains(&cpu)),
                    );
                }
                self.scrollbar(c, Scroll::Inspect);
            }
            Dialog::Inspect(d) => {
                self.inspect_body(c, body, d);
                self.button(
                    c,
                    rect(r.right() - 248, r.bottom() - 54, 127, 33),
                    Control::new(
                        "Скопировать",
                        Cmd::Control(ControlOp::Copy(CopyKind::Inspect)),
                    ),
                );
                self.button(
                    c,
                    rect(r.right() - 111, r.bottom() - 54, 111, 33),
                    Control::new("Закрыть", Cmd::Dialog(DialogOp::Cancel)).active(true),
                );
                return;
            }
            Dialog::Help => {
                let shortcuts = [
                    ("Переключить вкладку", "Ctrl+1 / 2 / 3"),
                    ("Следующая или предыдущая", "Ctrl+Tab / Ctrl+Shift+Tab"),
                    ("Поиск, несколько значений через |", "Ctrl+F"),
                    ("Пауза и продолжение", "Пробел"),
                    ("Обновить сейчас", "F5"),
                    ("Сведения или переход к процессу", "Enter"),
                    ("Выбрать несколько процессов", "Ctrl / Shift + щелчок"),
                    ("Выбрать все строки", "Ctrl+A"),
                    ("Скопировать", "Ctrl+C"),
                    ("Завершить или разъединить", "Delete"),
                    ("Масштаб интерфейса", "Ctrl+− / + / 0"),
                    ("Снять выделение или закрыть", "Esc"),
                    ("Выйти", "Ctrl+Q"),
                ];
                let step = (body.h / shortcuts.len() as i32).max(23);
                for (idx, (action, hotkey)) in shortcuts.into_iter().enumerate() {
                    let b = body.with_y(body.y + step * idx as i32, step);
                    c.left(b, action, 13, t.label);
                    c.right(b, hotkey, 13, t.accent);
                }
                c.left(
                    rect(r.x, r.bottom() - 55, r.w - 140, 32),
                    concat!("Tasker  ", env!("CARGO_PKG_VERSION"), "    ·    Linux"),
                    12,
                    t.muted,
                );
                self.button(
                    c,
                    rect(r.right() - 110, r.bottom() - 55, 110, 33),
                    Control::new("Закрыть", Cmd::Dialog(DialogOp::Cancel)).active(true),
                );
                return;
            }
        }
        self.button(
            c,
            rect(r.right() - 258, r.bottom() - 53, 102, 34),
            Control::new("Отмена", Cmd::Dialog(DialogOp::Cancel)),
        );
        let b = rect(r.right() - 145, r.bottom() - 53, 145, 34);
        if destructive {
            self.danger(c, b, button, Cmd::Dialog(DialogOp::Confirm));
        } else {
            self.button(
                c,
                b,
                Control::new(button, Cmd::Dialog(DialogOp::Confirm)).active(true),
            );
        }
    }
}

// Do not blend the whole backdrop and three shadow layers underneath the
// opaque panel on every live update. Leave its rounded corners uncovered.
fn tint_around(c: &mut Canvas, r: Rect, panel: Rect, color: Color, alpha: u8) {
    let center = panel.inset(10, 10);
    if center.w <= 0 || center.h <= 0 {
        c.tint(r, color, alpha);
        return;
    }
    c.tint(r.with_y(r.y, center.y - r.y), color, alpha);
    c.tint(
        r.with_y(center.bottom(), r.bottom() - center.bottom()),
        color,
        alpha,
    );
    let mid = r.with_y(center.y, center.h);
    c.tint(mid.with_x(r.x, center.x - r.x), color, alpha);
    c.tint(
        mid.with_x(center.right(), r.right() - center.right()),
        color,
        alpha,
    );
}

fn shadow(c: &mut Canvas, area: Rect) {
    for v in [8, 5, 3] {
        let r = area.inset(-v, -v);
        tint_around(c, r.with_y(r.y + 3, r.h), area, 0x06080e, 18);
    }
    c.panel(area, 10, c.t.surface, c.t.border);
}

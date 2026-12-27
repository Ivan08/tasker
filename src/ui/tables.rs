use super::*;
use tasker::linux::{Process, SocketState};

fn columns<T: Copy>(
    r: Rect,
    list: &[T],
    width: impl Fn(T) -> i32,
    first: usize,
) -> (Vec<(T, Rect)>, bool) {
    let extra = if list.iter().copied().map(&width).sum::<i32>() > r.w - 10 {
        42
    } else {
        0
    };
    let mut available = r.w - 10 - extra;
    let min = width(list[0]).min(r.w / 2);
    let mut visible = vec![];
    let skip = if extra > 0 {
        first.min(list.len().saturating_sub(2))
    } else {
        0
    };
    for &col in list.iter().skip(1 + skip) {
        let w = width(col);
        if available - w < min {
            break;
        }
        visible.push((col, w));
        available -= w;
    }
    let mut result = vec![(list[0], r.with_x(r.x, available))];
    let mut x = r.x + available;
    for (col, w) in visible {
        result.push((col, r.with_x(x, w)));
        x += w;
    }
    (result, extra > 0)
}

fn header(c: &mut Canvas, r: Rect, label: &str, right: bool, active: bool, down: bool) {
    let t = c.t;
    let col = if active { t.accent } else { t.muted };
    let align = if right { Align::Right } else { Align::Left };
    let x = if right { r.x + 5 } else { r.x + 10 };
    let text = rect(x, r.y, r.right() - x - if active { 22 } else { 8 }, r.h);
    c.text(text, label, TextStyle::new(12, true, align), col);
    if active {
        let x = if right {
            r.right() - 19
        } else {
            (text.x + c.measure(label, 12, true) + 4).min(r.right() - 18)
        };
        c.icon(
            if down { Icon::ArrowDown } else { Icon::ArrowUp },
            rect(x, r.mid() - 7, 14, 14),
            col,
        );
    }
}

fn section(c: &mut Canvas, r: Rect, title: &str, count: usize) {
    c.strong(rect(r.x + 15, r.y, 190, r.h), title, 15, c.t.text);
    let w = c.measure(title, 15, true);
    let number = count.to_string();
    let badge = rect(
        r.x + 24 + w,
        r.mid() - 10,
        c.measure(&number, 12, true) + 16,
        21,
    );
    c.round(badge, 9, c.t.hover);
    c.center(badge, &number, 12, c.t.label);
}
fn empty(c: &mut Canvas, area: Rect, text: &str, sub: &str) {
    c.icon(
        Icon::Search,
        rect(area.cx() - 14, area.mid() - 42, 28, 28),
        c.t.subtle,
    );
    c.center(area.with_y(area.mid() - 7, 23), text, 15, c.t.text);
    c.text(
        area.with_y(area.mid() + 18, 25),
        sub,
        TextStyle::new(13, false, Align::Center),
        c.t.muted,
    );
}
fn badge(c: &mut Canvas, r: Rect, n: usize) {
    let text = n.to_string();
    let w = c.measure(&text, 11, true) + 13;
    let b = rect(r.x, r.mid() - 9, w, 18);
    c.round(b, 8, c.t.active);
    c.center(b, &text, 11, c.t.accent);
}

fn name_cell(
    c: &mut Canvas,
    r: Rect,
    p: &Process,
    group: (bool, bool, usize),
    depth: usize,
    bg: Color,
    owner_group: bool,
) {
    let t = c.t;
    let (expandable, expanded, count) = group;
    let indent = (depth as i32 * 16).min((r.w - 120).max(0));
    let mut x = r.x + 11 + indent;
    if expandable {
        c.icon(
            if expanded { Icon::Down } else { Icon::Right },
            rect(x - 4, r.mid() - 7, 14, 14),
            t.muted,
        );
        x += 16;
    } else if depth > 0 {
        x += 16;
    }
    let icon = rect(x, r.mid() - 10, 20, 20);
    let name = if owner_group {
        c.icon(Icon::User, icon, t.accent);
        p.identity.user.as_ref()
    } else {
        c.app_icon(&p.identity.name, p.identity.kernel, icon, bg);
        &p.identity.name
    };
    x += 29;
    let max = r.right() - x - 8;
    let w = if count > 1 || owner_group {
        max - 39
    } else {
        max
    };
    c.text(
        rect(x, r.y, w, r.h),
        name,
        TextStyle::new(13, count > 1 || owner_group, Align::Left),
        t.text,
    );
    if count > 1 || owner_group {
        let text_w = c.measure(name, 13, true).min(w);
        badge(c, r.with_x(x + text_w + 7, 36), count);
    }
}
fn state(c: &mut Canvas, r: Rect, label: &str, color: Color) {
    c.dot(r.x + 13, r.mid(), 3., color);
    c.left(rect(r.x + 24, r.y, r.w - 27, r.h), label, 12, color);
}

impl App {
    fn shift_controls(&mut self, c: &mut Canvas, r: Rect) {
        self.tool(
            c,
            rect(r.right() - 51, r.mid() - 13, 23, 26),
            Icon::Left,
            Control::new(
                "Предыдущий столбец",
                Cmd::Table(TableOp::ShiftColumns(false)),
            ),
        );
        self.tool(
            c,
            rect(r.right() - 27, r.mid() - 13, 23, 26),
            Icon::Right,
            Control::new("Следующий столбец", Cmd::Table(TableOp::ShiftColumns(true))),
        );
    }
    pub(super) fn processes(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        let wide = r.w >= 970;
        let detail_w = (r.w * 24 / 100).clamp(286, 385);
        let show = if wide {
            self.views.details
        } else {
            self.views.drawer
        };
        // Keep the list interactive beside the numbers even in a narrow
        // window. The table already supports paging through hidden columns.
        let area = r.with_x(r.x, r.w - if show { detail_w + 12 } else { 0 });
        if show {
            c.fill(r.with_x(area.right() - 12, 36), t.bg);
        }
        c.panel(area, 10, t.surface, t.border);
        let bar = area.with_y(r.y + 1, 44);
        let groups = self.tasks.view;
        let title = match groups {
            View::Apps => "Приложения",
            View::Users => "Пользователи",
            View::Tree if bar.w < 480 => "Дерево",
            View::Tree => "Дерево процессов",
            View::List => "Процессы",
            View::Map => "Распределение",
        };
        let count = if matches!(groups, View::Apps | View::Map | View::Users) {
            self.tasks.rows.iter().filter(|r| r.depth == 0).count()
        } else {
            self.tasks.matched
        };
        section(c, bar, title, count);
        let mut x = bar.right() - 10;
        if !self.tasks.selected.is_empty() {
            x -= 32;
            self.tool(
                c,
                rect(x, bar.mid() - 15, 30, 30),
                Icon::More,
                Control::new(
                    "Действия с процессом",
                    Cmd::Window(WindowOp::Menu(MenuKind::Task)),
                ),
            );
            x -= 110;
            self.danger(
                c,
                rect(x, bar.mid() - 14, 103, 28),
                "Завершить",
                Cmd::Process(ProcessOp::Action(Request::Terminate)),
            );
            if let Some(key) = self.single_key() {
                x -= 35;
                self.tool(
                    c,
                    rect(x, bar.mid() - 15, 30, 30),
                    Icon::Info,
                    Control::new("Графики и сведения · Enter", Cmd::Dialog(DialogOp::Inspect)),
                );
                x -= 34;
                self.tool(
                    c,
                    rect(x, bar.mid() - 15, 30, 30),
                    Icon::Network,
                    Control::new(
                        "Подключения процесса",
                        Cmd::Socket(SocketOp::JumpSockets(key)),
                    ),
                );
            } else {
                c.right(
                    rect(x - 175, bar.y, 160, bar.h),
                    &format!("Выбрано  {}", self.tasks.selected.len()),
                    12,
                    t.accent,
                );
            }
        } else if matches!(groups, View::Apps | View::Tree | View::Users) {
            self.button(
                c,
                rect(x - 214, bar.mid() - 14, 104, 28),
                Control::new("Раскрыть", Cmd::Task(TaskOp::AllBranches(true))),
            );
            self.button(
                c,
                rect(x - 104, bar.mid() - 14, 104, 28),
                Control::new("Свернуть", Cmd::Task(TaskOp::AllBranches(false))),
            );
        } else if groups != View::Map {
            c.right(
                rect(x - 325, bar.y, 315, bar.h),
                if bar.w < 520 {
                    "Двойной щелчок · графики"
                } else {
                    "Двойной щелчок открывает графики процесса"
                },
                12,
                t.muted,
            );
        }
        let top = bar.bottom();
        c.fill(rect(area.x + 1, top, area.w - 2, 1), t.border);
        let body = rect(area.x + 1, top + 1, area.w - 2, area.bottom() - top - 6);
        if groups == View::Map {
            self.treemap(c, body.inset(6, 5));
        } else {
            self.process_table(c, body);
        }
        if show {
            let sidebar = r.with_x(r.right() - detail_w, detail_w);
            self.detail_panel(c, sidebar);
        }
    }

    fn process_table(&mut self, c: &mut Canvas, area: Rect) {
        let t = c.t;
        let head = area.with_y(area.y, HEADER - 4);
        let (cols, extra) = columns(
            head,
            &self.tasks.columns,
            Column::width,
            self.views.first_column[0],
        );
        c.fill(head, t.raised);
        for &(col, r) in &cols {
            let name = if col == Column::Name && self.tasks.view == View::Users {
                "Пользователь / процесс"
            } else {
                col.label()
            };
            let tip = match col {
                Column::Gpu => "Загрузка самого занятого движка · сортировать".into(),
                Column::GpuMemory => "Память на всех GPU, включая общую с CPU · сортировать".into(),
                _ => format!("{name} · сортировать"),
            };
            let hot = self.hit(r, Cmd::Task(TaskOp::Sort(col)), tip);
            if hot {
                c.fill(r, t.hover);
            }
            header(
                c,
                r,
                name,
                col.right(),
                col == self.tasks.by,
                self.tasks.descending,
            );
        }
        if extra {
            self.shift_controls(c, head);
        }
        c.fill(rect(head.x, head.bottom(), head.w, 1), t.border);
        let body = area.with_y(head.bottom() + 1, area.bottom() - head.bottom() - 1);
        let visible = body.h / ROW;
        let start = self.scroll_range(
            Scroll::Tasks,
            body,
            self.tasks.rows.len() as i32 * ROW + body.h % ROW,
            ROW,
        ) / ROW;
        let mut hits = Vec::new();
        if self.tasks.rows.is_empty() {
            empty(
                c,
                body,
                "Процессы не найдены",
                "Измените запрос или снимите фильтр владельца",
            );
        }
        let tasks = &self.snap.processes;
        for (i, row) in self
            .tasks
            .rows
            .iter()
            .enumerate()
            .skip(start as usize)
            .take(visible as usize)
        {
            let y = body.y + (i as i32 - start) * ROW;
            let r = body.with_y(y, ROW);
            let proc = &tasks[row.index];
            let selected = row
                .indices()
                .all(|index| self.tasks.selected.contains(&tasks[index].key));
            let hover = r.contains(self.input.pointer);
            let bg = if selected {
                t.active
            } else if hover {
                t.hover
            } else {
                t.surface
            };
            if bg != t.surface {
                c.fill(r, bg);
            }
            if selected || row.pinned {
                c.round(
                    rect(r.x + 1, r.y + 4, 3, r.h - 8),
                    2,
                    if row.pinned { t.orange } else { t.accent },
                );
            }
            let tip = if hover && row.user_group() {
                format!(
                    "{} · UID {} · Процессов {}",
                    proc.identity.user,
                    proc.identity.uid,
                    row.count()
                )
            } else if hover {
                let path = &proc.identity.path;
                if !path.is_empty() {
                    path.clone()
                } else {
                    proc.identity.name.clone()
                }
            } else {
                String::new()
            };
            hits.push(Hit {
                rect: r,
                cmd: Cmd::Task(TaskOp::Row(i)),
                tip,
            });
            let ram_total = self.snap.system.memory.total.max(1) as f64;
            for &(col, slot) in &cols {
                let cell = slot.with_y(y, ROW);
                if col == Column::Name {
                    let expandable = row.group.is_some();
                    name_cell(
                        c,
                        cell,
                        proc,
                        (expandable, row.expanded, row.count()),
                        row.depth,
                        bg,
                        row.user_group(),
                    );
                    if expandable {
                        let dx = (row.depth as i32 * 16).min((cell.w - 120).max(0));
                        hits.push(Hit {
                            rect: rect(cell.x + dx, y, 24, ROW),
                            cmd: Cmd::Task(TaskOp::Expand(i)),
                            tip: if row.expanded {
                                "Свернуть".into()
                            } else {
                                "Раскрыть".into()
                            },
                        });
                    }
                    continue;
                }
                let s = row.cell(col, tasks);
                if col == Column::State && row.count() == 1 && !row.user_group() {
                    let color = match proc.state.0 {
                        b'R' => t.green,
                        b'T' | b't' | b'D' => t.orange,
                        b'Z' => t.red,
                        _ => t.muted,
                    };
                    state(c, cell, &s, color);
                    continue;
                }
                let (amount, hue) = match col {
                    Column::Cpu => (row.usage.cpu / 10., t.blue),
                    Column::Ram => (row.usage.rss as f64 / ram_total * 16., t.violet),
                    Column::Read => (row.usage.io.map_or(0., |v| v.input) / 4e6, t.orange),
                    Column::Write => (row.usage.io.map_or(0., |v| v.output) / 4e6, t.orange),
                    Column::GpuMemory => (row.usage.gpu_memory.unwrap_or(0) as f64 / 1e9, t.pink),
                    Column::Gpu => (row.usage.gpu.unwrap_or_default() / 20., t.pink),
                    Column::Tcp => (row.usage.tcp.map_or(0., |v| v.total()) / 1e6, t.green),
                    _ => (0., t.muted),
                };
                if amount > 0.015 && !selected {
                    let alpha = amount.min(1.).sqrt() as f32 * 0.23;
                    c.fill(cell.inset(1, 1), mix(bg, hue, alpha));
                }
                let subdued = matches!(s.as_str(), "0" | "0%" | "—" | "0 Б");
                let color = if subdued {
                    t.subtle
                } else if amount > 0.45 {
                    hue
                } else if matches!(col, Column::Pid | Column::User | Column::Parent) {
                    t.muted
                } else {
                    t.text
                };
                c.text(
                    cell.inset(9, 0),
                    &s,
                    TextStyle::new(
                        13,
                        amount > 0.8,
                        if col.right() {
                            Align::Right
                        } else {
                            Align::Left
                        },
                    ),
                    color,
                );
            }
            c.fill(
                rect(r.x + 10, r.bottom() - 1, r.w - 20, 1),
                mix(t.rule, bg, 0.28),
            );
        }
        self.hits.extend(hits);
        self.scrollbar(c, Scroll::Tasks);
    }

    pub(super) fn connections(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        c.panel(r, 10, t.surface, t.border);
        let bar = r.with_y(r.y + 1, 46);
        section(c, bar, "Подключения", self.net.matched);
        let mut x = bar.x + 226;
        for (label, count, color) in [
            ("Слушают", self.net.listens, t.blue),
            ("Установлены", self.net.established, t.green),
            ("UDP", self.net.udp, t.violet),
        ] {
            let name = format!("{label}  {count}");
            let w = c.measure(&name, 12, false);
            if x + w < bar.right() - 110 {
                c.dot(x, bar.mid(), 3., color);
                c.left(rect(x + 10, bar.y, w + 3, bar.h), &name, 12, t.label);
                x += w + 33;
            }
        }
        self.tool(
            c,
            rect(bar.right() - 46, bar.mid() - 15, 32, 30),
            Icon::Refresh,
            Control::new("Обновить · F5", Cmd::Control(ControlOp::Refresh)),
        );
        let body = r.inset(1, 0);
        let head = body.with_y(bar.bottom(), HEADER);
        let list = self.net.columns();
        let other_width: i32 = list
            .iter()
            .copied()
            .filter(|&col| col != SocketColumn::Path)
            .map(SocketColumn::width)
            .sum();
        let (cols, extra) = columns(
            head,
            &list,
            |col| {
                if col == SocketColumn::Path {
                    (head.w - 10 - other_width).clamp(170, col.width())
                } else {
                    col.width()
                }
            },
            self.views.first_column[1],
        );
        c.fill(head, t.raised);
        for &(col, cell) in &cols {
            if self.hit(
                cell,
                Cmd::Socket(SocketOp::SortSocket(col)),
                format!("{} · сортировать", col.label()),
            ) {
                c.fill(cell, t.hover);
            }
            header(
                c,
                cell,
                col.label(),
                col.right(),
                col == self.net.by,
                self.net.descending,
            );
        }
        if extra {
            self.shift_controls(c, head);
        }
        c.fill(rect(head.x, head.bottom(), head.w, 1), t.border);
        let bottom = rect(body.x, body.bottom() - 51, body.w, 50);
        let rows = body.with_y(head.bottom() + 1, bottom.y - head.bottom() - 1);
        let start = self.scroll_range(
            Scroll::Sockets,
            rows,
            self.net.rows.len() as i32 * ROW + rows.h % ROW,
            ROW,
        ) / ROW;
        if self.net.rows.is_empty() {
            empty(
                c,
                rows,
                "Нет подходящих подключений",
                "Проверьте фильтры, порт или имя процесса",
            );
        }
        let mut hits = Vec::new();
        for (i, row) in self
            .net
            .rows
            .iter()
            .enumerate()
            .skip(start as usize)
            .take((rows.h / ROW) as usize)
        {
            let r = rows.with_y(rows.y + (i as i32 - start) * ROW, ROW);
            let conn = &self.snap.connections[row.index];
            let selected = if row.group.is_some() {
                row.group == self.net.focused_group
            } else {
                Some(conn.id) == self.net.selected
            };
            let hot = r.contains(self.input.pointer);
            let bg = if selected {
                t.active
            } else if hot {
                t.hover
            } else {
                t.surface
            };
            if bg != t.surface {
                c.fill(r, bg);
            }
            let pinned = self.net.pinned.contains(&conn.id);
            if selected || pinned {
                c.round(
                    rect(r.x + 1, r.y + 4, 3, r.h - 8),
                    2,
                    if pinned { t.orange } else { t.accent },
                );
            }
            let cmd = if row.group.is_some() {
                Cmd::Socket(SocketOp::SocketGroup(i))
            } else {
                Cmd::Socket(SocketOp::Connection(i))
            };
            let tip = if hot && row.group.is_none() {
                format!(
                    "{}   →   {}   ·   UID {}",
                    conn.id.local, conn.id.remote, conn.uid
                )
            } else {
                String::new()
            };
            hits.push(Hit {
                rect: r,
                cmd: cmd.clone(),
                tip,
            });
            for &(col, slot) in &cols {
                let cell = slot.with_y(r.y, ROW);
                if col == SocketColumn::Process {
                    if let Some(p) = owner(conn, &self.snap) {
                        name_cell(
                            c,
                            cell,
                            p,
                            (row.group.is_some(), row.expanded, row.count),
                            row.child as usize,
                            bg,
                            false,
                        );
                    } else {
                        if row.group.is_some() {
                            c.icon(
                                if row.expanded {
                                    Icon::Down
                                } else {
                                    Icon::Right
                                },
                                rect(cell.x + 5, r.mid() - 7, 14, 14),
                                t.muted,
                            );
                        }
                        let x = cell.x
                            + if row.group.is_some() || row.child {
                                27
                            } else {
                                11
                            };
                        c.icon(Icon::Gear, rect(x, r.mid() - 9, 18, 18), t.muted);
                        let name = socket_cell(conn, col, &self.snap);
                        c.left(rect(x + 26, r.y, cell.w - 66, r.h), &name, 13, t.muted);
                        if row.count > 1 {
                            badge(c, cell.with_x(cell.right() - 46, 40), row.count);
                        }
                    }
                    continue;
                }
                let s = if row.group.is_some() {
                    if col != SocketColumn::Path {
                        continue;
                    }
                    // Groups are keyed by the primary owner's UID and executable.
                    owner(conn, &self.snap)
                        .map(|p| p.identity.path.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(NA)
                        .to_owned()
                } else {
                    socket_cell(conn, col, &self.snap)
                };
                if col == SocketColumn::Path && s != NA {
                    hits.push(Hit {
                        rect: cell,
                        cmd: cmd.clone(),
                        tip: s.clone(),
                    });
                }
                if col == SocketColumn::State {
                    let color = match conn.state {
                        SocketState::LISTEN => t.blue,
                        SocketState::ESTABLISHED => t.green,
                        SocketState::UNCONNECTED => t.violet,
                        SocketState(6) => t.muted,
                        _ => t.orange,
                    };
                    state(c, cell, &s, color);
                    continue;
                }
                let color = if s == NA || s == "0" {
                    t.subtle
                } else if col == SocketColumn::Pid {
                    t.muted
                } else {
                    t.text
                };
                c.text(
                    cell.inset(9, 0),
                    &s,
                    TextStyle::new(
                        13,
                        matches!(col, SocketColumn::Port | SocketColumn::PeerPort),
                        if col.right() {
                            Align::Right
                        } else {
                            Align::Left
                        },
                    ),
                    color,
                );
            }
            c.fill(
                rect(r.x + 10, r.bottom() - 1, r.w - 20, 1),
                mix(t.rule, bg, 0.3),
            );
        }
        self.hits.extend(hits);
        self.scrollbar(c, Scroll::Sockets);
        c.fill(rect(bottom.x, bottom.y, bottom.w, 1), t.border);
        if let Some(conn) = self.net.selected(&self.snap) {
            let mut info = format!("{}    →    {}", conn.id.local, conn.id.remote);
            if let Some(us) = conn.rtt_us {
                info += &format!("    ·    RTT {:.1} мс", us as f64 / 1000.);
            }
            if conn.owners.len() > 1 {
                info += &format!("    ·    Владельцев {}", conn.owners.len());
            }
            let owner = conn.owners.first().copied();
            let disconnect = conn.can_disconnect();
            let mut x = bottom.right() - 12;
            if disconnect {
                x -= 114;
                self.danger(
                    c,
                    rect(x, bottom.mid() - 15, 114, 30),
                    "Разъединить",
                    Cmd::Dialog(DialogOp::Disconnect),
                );
                x -= 8;
            }
            if let Some(key) = owner {
                x -= 116;
                self.button(
                    c,
                    rect(x, bottom.mid() - 15, 116, 30),
                    Control::new("К процессу", Cmd::Dialog(DialogOp::JumpProcess(key))),
                );
            }
            x -= 43;
            self.tool(
                c,
                rect(x, bottom.mid() - 15, 34, 30),
                Icon::Copy,
                Control::new(
                    "Скопировать строку",
                    Cmd::Control(ControlOp::Copy(CopyKind::Rows)),
                ),
            );
            c.left(
                rect(bottom.x + 14, bottom.y, x - bottom.x - 26, bottom.h),
                &info,
                13,
                t.label,
            );
        } else {
            c.left(
                bottom.inset(15, 0),
                "Двойной щелчок открывает процесс. Примеры поиска    port:443  |  pid:1234",
                12,
                t.muted,
            );
        }
    }

    fn detail_panel(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        c.panel(r, 10, t.surface, t.border);
        let sel = self.single_key().and_then(|k| self.snap.process(k));
        let multi = self.tasks.selected.len() > 1;
        let head = rect(r.x + 15, r.y + 9, r.w - 30, 37);
        let mut lines: Vec<(String, String, Option<Cmd>)> = vec![];
        let mut hardware = vec![];
        let s = &self.snap.system;
        let mut y = head.bottom() + 12;
        let mut usage = None;
        let mut description = String::new();
        if let Some(p) = sel {
            c.app_icon(
                &p.identity.name,
                p.identity.kernel,
                head.with_x(head.x, 30).with_y(head.mid() - 15, 30),
                t.surface,
            );
            c.strong(
                rect(head.x + 40, head.y, head.w - 99, head.h),
                &p.identity.name,
                16,
                t.text,
            );
            usage = Some((p.key, p.usage));
            description = p.identity.path.clone();
            lines.push(("PID".into(), p.key.pid.to_string(), None));
            if let Some(parent) = self.snap.by_pid(p.parent) {
                lines.push((
                    "Родитель".into(),
                    format!("{} · {}", parent.identity.name, p.parent),
                    Some(Cmd::Dialog(DialogOp::JumpProcess(parent.key))),
                ));
            }
            lines.extend([
                ("Владелец".into(), p.identity.user.to_string(), None),
                ("Состояние".into(), p.state.label().to_owned(), None),
                ("Потоки".into(), p.threads.to_string(), None),
                (
                    "Приоритет nice".into(),
                    p.nice.to_string(),
                    Some(Cmd::Window(WindowOp::Menu(MenuKind::Priority))),
                ),
                (
                    "Время работы".into(),
                    uptime(s.uptime.saturating_sub(p.key.start / s.host.tick_hz.max(1))),
                    None,
                ),
                (
                    "Время CPU".into(),
                    uptime(p.ticks / s.host.tick_hz.max(1)),
                    None,
                ),
                ("Виртуальная".into(), bytes(p.virtual_size), None),
            ]);
            if self.want_gpu() {
                for gpu in &s.gpus {
                    if let Some(client) = gpu.clients.get(&p.key.pid) {
                        let name = format!("GPU {}", gpu.vendor());
                        let metrics = [client.busy.map(percent), client.memory.map(bytes)]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" · ");
                        lines.push((
                            name,
                            metrics,
                            Some(Cmd::Plot(PlotOp::Device(Device::Gpu(gpu.name.clone())))),
                        ));
                    }
                }
            }
        } else if multi {
            c.icon(Icon::Grid, rect(head.x, head.mid() - 11, 22, 22), t.accent);
            c.strong(
                rect(head.x + 32, head.y, head.w - 95, head.h),
                &format!("Выбрано  {}", self.tasks.selected.len()),
                16,
                t.text,
            );
            for p in self
                .snap
                .processes
                .iter()
                .filter(|p| self.tasks.selected.contains(&p.key))
            {
                lines.push((
                    p.identity.name.clone(),
                    format!("PID {}", p.key.pid),
                    Some(Cmd::Dialog(DialogOp::JumpProcess(p.key))),
                ));
            }
        } else {
            c.icon(
                Icon::Computer,
                rect(head.x, head.mid() - 11, 22, 22),
                t.accent,
            );
            c.strong(
                rect(head.x + 33, head.y, head.w - 94, head.h),
                "Этот компьютер",
                15,
                t.text,
            );
            let host = &s.host;
            hardware.push((
                Icon::Computer,
                t.accent,
                host.name.clone(),
                host.os.clone(),
                format!("Linux {}", host.kernel),
                None,
            ));
            hardware.push((
                Icon::Cpu,
                t.blue,
                "Процессор".into(),
                host.cpu.clone(),
                format!(
                    "Ядер  {}    ·    Потоков  {}",
                    if host.physical > 0 {
                        host.physical.to_string()
                    } else {
                        NA.into()
                    },
                    s.cores.len()
                ),
                Some(Device::Cpu),
            ));
            hardware.push((
                Icon::Memory,
                t.violet,
                "Память".into(),
                format!("{} из {}", bytes(s.memory.used()), bytes(s.memory.total)),
                format!("Доступно  {}", bytes(s.memory.available)),
                Some(Device::Memory),
            ));
            for g in &s.gpus {
                hardware.push((
                    Icon::Gpu,
                    t.pink,
                    format!("GPU   {}", g.name),
                    g.model.clone(),
                    g.status_line(),
                    Some(Device::Gpu(g.name.clone())),
                ));
            }
            for d in &s.disks {
                hardware.push((
                    Icon::Disk,
                    t.orange,
                    format!("Диск   {}", d.name),
                    d.model.clone(),
                    format!("{}    ·    {}", d.kind, bytes(d.capacity)),
                    Some(Device::Disk(d.name.clone())),
                ));
            }
            for n in s.net.iter().filter(|n| n.name != "lo" && n.up) {
                hardware.push((
                    Icon::Network,
                    t.green,
                    if n.wireless { "Wi-Fi" } else { "Сеть" }.into(),
                    n.name.clone(),
                    format!("↓ {}    ↑ {}", speed(n.rates.input), speed(n.rates.output)),
                    Some(Device::Network(n.name.clone())),
                ));
            }
        }
        let selecting = sel.is_some() || multi;
        self.tool(
            c,
            rect(head.right() - 54, head.mid() - 14, 28, 28),
            Icon::Copy,
            Control::new(
                "Скопировать",
                Cmd::Control(ControlOp::Copy(if selecting {
                    CopyKind::Rows
                } else {
                    CopyKind::System
                })),
            ),
        );
        self.tool(
            c,
            rect(head.right() - 23, head.mid() - 14, 28, 28),
            Icon::Close,
            Control::new(
                "Закрыть сведения",
                if selecting {
                    Cmd::Table(TableOp::Deselect)
                } else {
                    Cmd::Task(TaskOp::Details)
                },
            ),
        );
        let inner = r.inset(15, 0);
        if !selecting {
            let body = rect(r.x + 1, y - 4, r.w - 2, r.bottom() - y - 3);
            let step = 79;
            let start = self.scroll_range(
                Scroll::Details,
                body,
                hardware.len() as i32 * step + body.h % step,
                step,
            ) / step;
            for (i, (icon, color, title, name, sub, device)) in hardware
                .into_iter()
                .skip(start as usize)
                .take((body.h / step) as usize)
                .enumerate()
            {
                let b = body.with_y(body.y + i as i32 * step, step);
                if let Some(dev) = device
                    && self.hit(b, Cmd::Plot(PlotOp::Device(dev)), format!("{name} · {sub}"))
                {
                    c.round(b.inset(6, 1), 7, t.hover);
                }
                let badge = rect(inner.x, b.y + 11, 31, 31);
                c.round(badge, 8, mix(t.surface, color, 0.12));
                c.icon(icon, badge.inset(6, 6), color);
                let text = rect(badge.right() + 11, b.y + 9, inner.w - 43, 17);
                c.strong(text, &title, 12, color);
                c.left(text.with_y(text.y + 20, 18), &name, 13, t.text);
                c.left(text.with_y(text.y + 40, 17), &sub, 12, t.muted);
                c.fill(rect(inner.x, b.bottom() - 1, inner.w, 1), t.rule);
            }
            self.scrollbar(c, Scroll::Details);
            return;
        }
        if !description.is_empty() && r.h > 400 {
            let path = inner.with_y(y - 9, 24);
            c.left(path, &description, 12, t.muted);
            self.hit(
                path,
                Cmd::Control(ControlOp::Copy(CopyKind::Path)),
                description,
            );
            y += 24;
        }
        if let Some((key, resources)) = usage {
            let step = ((inner.bottom() - y - 96) / 6).clamp(21, 28);
            self.process_numbers(c, inner.with_y(y, step * 6), key, resources);
            y += step * 6 + 7;
            c.fill(inner.with_y(y - 4, 1), t.rule);
        }
        let btn_y = inner.bottom() - 48;
        let body = rect(r.x + 2, y, r.w - 4, (btn_y - y - 12).max(26));
        let step = (body.h / (lines.len() as i32).max(1)).clamp(23, 29);
        let start = self.scroll_range(
            Scroll::Details,
            body,
            lines.len() as i32 * step + body.h % step,
            step,
        ) / step;
        for (i, (k, value, cmd)) in lines
            .into_iter()
            .skip(start as usize)
            .take((body.h / step) as usize)
            .enumerate()
        {
            let b = inner.with_y(y + i as i32 * step, step);
            let color = if let Some(action) = cmd {
                if self.hit(b, action, &value) {
                    c.round(b, 4, t.hover);
                }
                t.accent
            } else {
                t.text
            };
            c.left(b.with_x(b.x, inner.w * 45 / 100), &k, 12, t.muted);
            c.right(
                b.with_x(b.x + inner.w * 45 / 100, inner.w * 55 / 100),
                &value,
                13,
                color,
            );
        }
        self.scrollbar(c, Scroll::Details);
        c.fill(rect(r.x + 1, btn_y - 9, r.w - 2, 1), t.border);
        let w = (inner.w - 8) / 2;
        self.button(
            c,
            rect(inner.x, btn_y + 1, w, 32),
            Control::new(
                if multi {
                    "Действия"
                } else {
                    "Подробнее"
                },
                if multi {
                    Cmd::Window(WindowOp::Menu(MenuKind::Task))
                } else {
                    Cmd::Dialog(DialogOp::Inspect)
                },
            ),
        );
        self.danger(
            c,
            rect(inner.right() - w, btn_y + 1, w, 32),
            "Завершить",
            Cmd::Process(ProcessOp::Action(Request::Terminate)),
        );
    }

    pub(super) fn danger(&mut self, c: &mut Canvas, r: Rect, s: &str, cmd: Cmd) {
        let t = c.t;
        let hot = self.hit(r, cmd, "");
        c.panel(
            r,
            6,
            mix(t.surface, t.red, if hot { 0.25 } else { 0.12 }),
            mix(t.surface, t.red, 0.4),
        );
        c.center(r.inset(5, 0), s, 13, t.red);
    }

    fn treemap(&mut self, c: &mut Canvas, area: Rect) {
        let t = c.t;
        let mut items: Vec<_> = self
            .tasks
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                (
                    i,
                    if self.tasks.map_cpu {
                        r.usage.cpu
                    } else {
                        r.usage.rss as f64
                    },
                )
            })
            .filter(|(_, v)| *v > 0.)
            .collect();
        if items.is_empty() {
            empty(
                c,
                area,
                "Пока нет данных",
                "Дождитесь следующего обновления или измените поиск",
            );
            return;
        }
        items.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut tiles = Vec::new();
        split_map(&items, area, &mut tiles);
        let palette = [t.blue, t.violet, t.orange, t.green, t.pink, t.accent];
        for (i, r) in tiles {
            if r.w < 5 || r.h < 5 {
                continue;
            }
            let r = r.inset(1, 1);
            let row = &self.tasks.rows[i];
            let p = &self.snap.processes[row.index];
            let value = if self.tasks.map_cpu {
                percent(row.usage.cpu)
            } else {
                bytes(row.usage.rss)
            };
            let name = &p.identity.name;
            let selected = row.indices().all(|index| {
                self.tasks
                    .selected
                    .contains(&self.snap.processes[index].key)
            });
            let color = palette[row.index % palette.len()];
            let hover = r.contains(self.input.pointer);
            let bg = mix(t.surface, color, if hover { 0.40 } else { 0.23 });
            c.panel(
                r,
                5,
                bg,
                if selected {
                    t.text
                } else {
                    mix(bg, color, 0.38)
                },
            );
            if r.w > 48 && r.h >= 24 {
                c.strong(rect(r.x + 8, r.y + 5, r.w - 16, 18), name, 13, t.text);
            }
            if r.w > 64 && r.h > 45 {
                c.left(rect(r.x + 8, r.y + 24, r.w - 16, 17), &value, 12, t.label);
            }
            self.hit(r, Cmd::Task(TaskOp::Row(i)), format!("{name} · {value}"));
        }
    }
}

fn split_map(items: &[(usize, f64)], area: Rect, tiles: &mut Vec<(usize, Rect)>) {
    if area.w <= 0 || area.h <= 0 || items.is_empty() {
        return;
    }
    if items.len() == 1 {
        tiles.push((items[0].0, area));
        return;
    }
    let total: f64 = items.iter().map(|(_, v)| v).sum();
    let mut pos = 1;
    let mut sum = items[0].1;
    while pos < items.len() - 1 && sum + items[pos].1 * 0.5 < total / 2. {
        sum += items[pos].1;
        pos += 1;
    }
    let (a, b) = if area.w >= area.h {
        let size = (area.w as f64 * sum / total).round() as i32;
        (
            area.with_x(area.x, size),
            area.with_x(area.x + size, area.w - size),
        )
    } else {
        let size = (area.h as f64 * sum / total).round() as i32;
        (
            area.with_y(area.y, size),
            area.with_y(area.y + size, area.h - size),
        )
    };
    split_map(&items[..pos], a, tiles);
    split_map(&items[pos..], b, tiles);
}

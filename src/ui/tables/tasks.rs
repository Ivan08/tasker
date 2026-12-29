use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn process_table(&mut self, c: &mut Canvas, area: Rect) {
        let head = area.with_y(area.y, HEADER - 4);
        let (cols, extra) = columns(
            head,
            &self.tasks.columns,
            Column::width,
            self.views.first_column[0],
        );
        self.task_head(c, head, &cols, extra);
        let body = area.with_y(head.bottom() + 1, area.bottom() - head.bottom() - 1);
        let rows = self.visible_rows(Scroll::Tasks, body, self.tasks.rows.len());
        if self.tasks.rows.is_empty() {
            empty(
                c,
                body,
                tr("Процессы не найдены"),
                tr("Измените запрос или снимите фильтр владельца"),
            );
        }
        for (offset, i) in rows.enumerate() {
            let r = body.with_y(body.y + offset as i32 * ROW, ROW);
            self.task_row(c, r, &cols, i);
        }
        self.scrollbar(c, Scroll::Tasks);
    }

    fn task_row(&mut self, c: &mut Canvas, r: Rect, cols: &[(Column, Rect)], i: usize) {
        let tasks = &self.snap.processes;
        let ram_total = self.snap.system.memory.total.max(1) as f64;
        let row = &self.tasks.rows[i];
        let selected = row
            .indices()
            .all(|index| self.tasks.selected.contains(&tasks[index].key));
        let hover = r.contains(self.input.pointer);

        let bg = RowStyle {
            selected,
            hover,
            pinned: row.pinned,
        }
        .paint(c, r);
        let line = TaskLine {
            i,
            row,
            tasks,
            selected,
            hover,
            ram_total,
            bg,
        };
        line.paint(c, r, cols, &mut self.hits);
    }
    fn task_head(&mut self, c: &mut Canvas, head: Rect, cols: &[(Column, Rect)], extra: bool) {
        let t = c.t;
        c.fill(head, t.raised);
        for &(col, r) in cols {
            let name = if col == Column::Name && self.tasks.view == View::Users {
                tr("Пользователь / процесс")
            } else {
                col.label()
            };
            let tip = match col {
                Column::Gpu => tr("Загрузка самого занятого движка · сортировать").into(),
                Column::GpuMemory => {
                    tr("Память на всех GPU, включая общую с CPU · сортировать").into()
                }
                _ => tasker::local_format!("{name} · сортировать", "{name} · sort"),
            };
            let hot = self.hit(r, Cmd::Task(TaskOp::Sort(col)), tip);
            if hot {
                c.fill(r, t.hover);
            }

            Header {
                label: name,
                right: col.right(),
                descending: (col == self.tasks.by).then_some(self.tasks.descending),
            }
            .draw(c, r);
        }
        if extra {
            self.shift_controls(c, head);
        }
        c.fill(rect(head.x, head.bottom(), head.w, 1), t.border);
    }
}

struct TaskLine<'a> {
    i: usize,
    row: &'a TaskRow,
    tasks: &'a [Process],
    selected: bool,
    hover: bool,
    ram_total: f64,
    bg: Color,
}
impl TaskLine<'_> {
    fn paint(&self, c: &mut Canvas, r: Rect, cols: &[(Column, Rect)], hits: &mut Vec<Hit>) {
        let tip = if self.hover {
            self.tip()
        } else {
            String::new()
        };
        hits.push(Hit {
            rect: r,
            cmd: Cmd::Task(TaskOp::Row(self.i)),
            tip,
        });
        for &(col, slot) in cols {
            let cell = slot.with_y(r.y, ROW);
            if col == Column::Name {
                self.name(c, cell, hits);
            } else {
                self.value(c, cell, col);
            }
        }
        c.fill(
            rect(r.x + 10, r.bottom() - 1, r.w - 20, 1),
            mix(c.t.rule, self.bg, 0.28),
        );
    }

    fn tip(&self) -> String {
        let row = self.row;
        let proc = &self.tasks[row.index];
        if row.user_group() {
            tasker::local_format!(
                "{} · UID {} · Процессов {}",
                "{} · UID {} · Processes {}",
                proc.identity.user,
                proc.identity.uid,
                row.count()
            )
        } else if proc.identity.path.is_empty() {
            proc.identity.name.clone()
        } else {
            proc.identity.path.clone()
        }
    }
    fn name(&self, c: &mut Canvas, cell: Rect, hits: &mut Vec<Hit>) {
        let row = self.row;
        let name = NameCell {
            process: &self.tasks[row.index],
            expanded: row.group.is_some().then_some(row.expanded),
            depth: row.depth,
            count: row.count(),
            owner_group: row.user_group(),
        };
        name.draw(c, cell, self.bg);
        if name.expanded.is_some() {
            let dx = name.indent(cell);
            hits.push(Hit {
                rect: rect(cell.x + dx, cell.y, 24, ROW),
                cmd: Cmd::Task(TaskOp::Expand(self.i)),
                tip: if row.expanded {
                    tr("Свернуть").into()
                } else {
                    tr("Раскрыть").into()
                },
            });
        }
    }
    fn value(&self, c: &mut Canvas, cell: Rect, col: Column) {
        let Self {
            row,
            tasks,
            bg,
            selected,
            ..
        } = *self;
        let proc = &tasks[row.index];
        let t = c.t;
        let s = row.cell(col, tasks);
        if col == Column::State && row.count() == 1 && !row.user_group() {
            let color = state_color(proc.state.0, t);
            state(c, cell, &s, color);
            return;
        }

        let (amount, hue) = self.highlight(col, t);
        if amount > 0.015 && !selected {
            let alpha = amount.min(1.).sqrt() as f32 * 0.23;
            c.fill(cell.inset(1, 1), mix(bg, hue, alpha));
        }
        let color = value_color(&s, col, (amount, hue), t);
        let align = if col.right() {
            Align::Right
        } else {
            Align::Left
        };
        c.text(
            cell.inset(9, 0),
            &s,
            TextStyle::new(13, amount > 0.8, align),
            color,
        );
    }
    fn highlight(&self, col: Column, t: Theme) -> (f64, Color) {
        let (row, ram_total) = (self.row, self.ram_total);
        match col {
            Column::Cpu => (row.usage.cpu / 10., t.blue),
            Column::Ram => (row.usage.rss as f64 / ram_total * 16., t.violet),
            Column::Read => (row.usage.io.map_or(0., |v| v.input) / 4e6, t.orange),
            Column::Write => (row.usage.io.map_or(0., |v| v.output) / 4e6, t.orange),
            Column::GpuMemory => (row.usage.gpu_memory.unwrap_or(0) as f64 / 1e9, t.pink),
            Column::Gpu => (row.usage.gpu.unwrap_or_default() / 20., t.pink),
            Column::Tcp => (row.usage.tcp.map_or(0., |v| v.total()) / 1e6, t.green),
            _ => (0., t.muted),
        }
    }
}

fn state_color(code: u8, t: Theme) -> Color {
    match code {
        b'R' => t.green,
        b'T' | b't' | b'D' => t.orange,
        b'Z' => t.red,
        _ => t.muted,
    }
}
fn value_color(s: &str, col: Column, (amount, hue): (f64, Color), t: Theme) -> Color {
    let subdued = matches!(s, "0" | "0%" | "—" | "0 Б" | "0 B");
    if subdued {
        t.subtle
    } else if amount > 0.45 {
        hue
    } else if matches!(col, Column::Pid | Column::User | Column::Parent) {
        t.muted
    } else {
        t.text
    }
}

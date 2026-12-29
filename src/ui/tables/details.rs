use super::*;
use tasker::lang::tr;
type Detail = (String, String, Option<Cmd>);

struct Selection {
    lines: Vec<Detail>,
    usage: Option<(ProcessKey, linux::Resources)>,
    description: String,
}

impl App {
    pub(super) fn detail_panel(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        c.panel(r, 10, t.surface, t.border);
        let sel = self.single_key().and_then(|k| self.snap.process(k));
        let multi = self.tasks.selected.len() > 1;
        let head = rect(r.x + 15, r.y + 9, r.w - 30, 37);

        let y = head.bottom() + 12;
        let selection = if let Some(p) = sel {
            Some(self.process_detail(c, head, p))
        } else if multi {
            Some(self.multiple(c, head))
        } else {
            system_title(c, head);
            None
        };
        self.detail_tools(c, head, selection.is_some());
        if let Some(selection) = selection {
            self.selection_panel(c, r, y, selection);
            self.detail_buttons(c, r, multi);
        } else {
            self.hardware(c, r, y);
        }
    }

    fn process_detail(&self, c: &mut Canvas, head: Rect, p: &Process) -> Selection {
        let t = c.t;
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

        let mut lines = self.process_lines(p);
        if self.want_gpu() {
            self.gpu_lines(p, &mut lines);
        }
        Selection {
            lines,
            usage: Some((p.key, p.usage)),
            description: p.identity.path.clone(),
        }
    }
    fn process_lines(&self, p: &Process) -> Vec<Detail> {
        let s = &self.snap.system;
        let mut lines = vec![];
        lines.push(("PID".into(), p.key.pid.to_string(), None));
        if let Some(parent) = self.snap.by_pid(p.parent) {
            lines.push((
                tr("Родитель").into(),
                format!("{} · {}", parent.identity.name, p.parent),
                Some(Cmd::Dialog(DialogOp::JumpProcess(parent.key))),
            ));
        }
        lines.extend([
            (tr("Владелец").into(), p.identity.user.to_string(), None),
            (tr("Состояние").into(), p.state.label().to_owned(), None),
            (tr("Потоки").into(), p.threads.to_string(), None),
            (
                tr("Приоритет nice").into(),
                p.nice.to_string(),
                Some(Cmd::Window(WindowOp::Menu(MenuKind::Priority))),
            ),
            (
                tr("Время работы").into(),
                uptime(s.uptime.saturating_sub(p.key.start / s.host.tick_hz.max(1))),
                None,
            ),
            (
                tr("Время CPU").into(),
                uptime(p.ticks / s.host.tick_hz.max(1)),
                None,
            ),
            (tr("Виртуальная").into(), bytes(p.virtual_size), None),
        ]);

        lines
    }
    fn gpu_lines(&self, p: &Process, lines: &mut Vec<Detail>) {
        let s = &self.snap.system;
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

    fn multiple(&self, c: &mut Canvas, head: Rect) -> Selection {
        let t = c.t;
        let mut lines = vec![];
        c.icon(Icon::Grid, rect(head.x, head.mid() - 11, 22, 22), t.accent);
        c.strong(
            rect(head.x + 32, head.y, head.w - 95, head.h),
            &tasker::local_format!("Выбрано  {}", "Selected  {}", self.tasks.selected.len()),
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
        Selection {
            lines,
            usage: None,
            description: String::new(),
        }
    }
    fn detail_tools(&mut self, c: &mut Canvas, head: Rect, selecting: bool) {
        self.tool(
            c,
            rect(head.right() - 54, head.mid() - 14, 28, 28),
            Icon::Copy,
            Control::new(
                tr("Скопировать"),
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
                tr("Закрыть сведения"),
                if selecting {
                    Cmd::Table(TableOp::Deselect)
                } else {
                    Cmd::Task(TaskOp::Details)
                },
            ),
        );
    }
    fn selection_panel(&mut self, c: &mut Canvas, r: Rect, mut y: i32, selection: Selection) {
        let inner = r.inset(15, 0);
        let t = c.t;
        let Selection {
            lines,
            usage,
            description,
        } = selection;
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

        self.detail_rows(c, body, inner, lines);
    }
    fn detail_rows(&mut self, c: &mut Canvas, body: Rect, inner: Rect, lines: Vec<Detail>) {
        let t = c.t;
        let y = body.y;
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
    }
    fn detail_buttons(&mut self, c: &mut Canvas, r: Rect, multi: bool) {
        let t = c.t;
        let inner = r.inset(15, 0);
        let btn_y = inner.bottom() - 48;
        c.fill(rect(r.x + 1, btn_y - 9, r.w - 2, 1), t.border);
        let w = (inner.w - 8) / 2;
        self.button(
            c,
            rect(inner.x, btn_y + 1, w, 32),
            Control::new(
                if multi {
                    tr("Действия")
                } else {
                    tr("Подробнее")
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
            tr("Завершить"),
            Cmd::Process(ProcessOp::Action(Request::Terminate)),
        );
    }
}

fn system_title(c: &mut Canvas, head: Rect) {
    let t = c.t;
    c.icon(
        Icon::Computer,
        rect(head.x, head.mid() - 11, 22, 22),
        t.accent,
    );
    c.strong(
        rect(head.x + 33, head.y, head.w - 94, head.h),
        tr("Этот компьютер"),
        15,
        t.text,
    );
}

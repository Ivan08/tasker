use super::*;
use linux::{Gpu, GpuUsage};
use tasker::lang::tr;
type Client = (ProcessKey, GpuUsage);

struct Columns {
    name: Rect,
    pid: Rect,
    gpu: Rect,
    mem: Rect,
}
impl Columns {
    fn new(bar: Rect) -> Self {
        let name = bar.with_x(bar.x + 12, bar.w - 405);
        let pid = bar.with_x(bar.right() - 380, 80);
        let gpu = bar.with_x(bar.right() - 285, 120);
        let mem = bar.with_x(bar.right() - 152, 136);
        Self {
            name,
            pid,
            gpu,
            mem,
        }
    }
    fn values(&self, c: &mut Canvas, r: Rect, key: ProcessKey, usage: GpuUsage) {
        let (pid, gpu, mem) = (self.pid, self.gpu, self.mem);
        let (y, step, t) = (r.y, r.h, c.t);
        c.right(pid.with_y(y, step), &key.pid.to_string(), 13, t.muted);
        c.right(
            gpu.with_y(y, step),
            &usage.busy.map_or_else(|| NA.into(), percent),
            13,
            t.pink,
        );
        c.right(
            mem.with_y(y, step),
            &usage.memory.map_or_else(|| NA.into(), bytes),
            13,
            t.text,
        );
        c.fill(rect(r.x + 7, r.bottom() - 1, r.w - 14, 1), t.rule);
    }
}

impl App {
    pub(super) fn gpu_processes(&mut self, c: &mut Canvas, id: &str, area: Rect) {
        let t = c.t;
        let Some(g) = self.snap.system.gpus.iter().find(|g| g.name == id) else {
            return;
        };

        let clients = self.gpu_clients(g);
        let caption = if g.driver == "nvidia" {
            tr("Загрузка по выборкам драйвера · Память без дубликатов")
        } else {
            tr("Доступные клиенты DRM · Общие буферы могут учитываться у нескольких процессов")
        };
        let top = area.with_y(area.y, 29);
        c.left(top, caption, 12, t.muted);
        let bar = area.with_y(top.bottom() + 5, 36);
        c.round(bar, 6, t.raised);
        let columns = Columns::new(bar);
        self.client_header(c, &columns);
        let body = area.with_y(bar.bottom() + 4, area.bottom() - bar.bottom() - 4);
        self.client_list(c, body, &columns, clients);
    }
    fn client_list(&mut self, c: &mut Canvas, body: Rect, columns: &Columns, clients: Vec<Client>) {
        let t = c.t;
        if clients.is_empty() {
            c.center(
                body,
                tr("Нет доступных показаний по процессам"),
                14,
                t.muted,
            );
            return;
        }
        let step = 42;
        let start = self.scroll_range(
            Scroll::Performance,
            body,
            clients.len() as i32 * step + body.h % step,
            step,
        ) / step;
        for (i, client) in clients
            .into_iter()
            .skip(start as usize)
            .take((body.h / step) as usize)
            .enumerate()
        {
            let r = body.with_y(body.y + i as i32 * step, step);
            self.gpu_client(c, r, columns, client);
        }
        self.scrollbar(c, Scroll::Performance);
    }

    fn gpu_clients(&self, g: &Gpu) -> Vec<Client> {
        let mut clients: Vec<_> = g
            .clients
            .iter()
            .filter_map(|(&pid, &usage)| {
                let p = self.snap.by_pid(pid)?;
                Some((p.key, usage))
            })
            .collect();
        clients.sort_by(|(p, a), (q, b)| {
            let load = b.busy.unwrap_or(-1.).total_cmp(&a.busy.unwrap_or(-1.));
            let memory = b.memory.cmp(&a.memory);
            if self.views.gpu_by_load {
                load.then(memory)
            } else {
                memory.then(load)
            }
            .then(p.pid.cmp(&q.pid))
        });
        clients
    }
    fn client_header(&mut self, c: &mut Canvas, columns: &Columns) {
        let Columns {
            name,
            pid,
            gpu,
            mem,
        } = *columns;
        let t = c.t;
        c.strong(name, tr("Процесс"), 13, t.label);
        c.right(pid, "PID", 12, t.label);
        for (b, label, active) in [
            (gpu, tr("Загрузка GPU"), self.views.gpu_by_load),
            (mem, tr("Память GPU"), !self.views.gpu_by_load),
        ] {
            if !active {
                self.hit(b, Cmd::Plot(PlotOp::GpuSort), tr("Сортировать по убыванию"));
            }
            let label = if active {
                format!("{label}  ↓")
            } else {
                label.to_owned()
            };
            c.right(b, &label, 12, if active { t.accent } else { t.label });
        }
    }
    fn gpu_client(&mut self, c: &mut Canvas, r: Rect, columns: &Columns, (key, usage): Client) {
        let (y, step, t, name) = (r.y, r.h, c.t, columns.name);
        let Some(p) = self.snap.process(key) else {
            return;
        };
        let bg = if r.contains(self.input.pointer) {
            t.hover
        } else {
            t.surface
        };
        if bg != t.surface {
            c.round(r, 5, bg);
        }
        c.app_icon(
            &p.identity.name,
            p.identity.kernel,
            rect(name.x, y + 10, 22, 22),
            bg,
        );
        c.strong(
            rect(name.x + 34, y, name.w - 34, step),
            &p.identity.name,
            13,
            t.text,
        );
        columns.values(c, r, key, usage);
        self.hits.push(Hit {
            rect: r,
            cmd: Cmd::Dialog(DialogOp::JumpProcess(key)),
            tip: tasker::local_format!(
                "Открыть {} во вкладке процессов",
                "Open {} in Processes",
                p.identity.name
            ),
        });
    }
}

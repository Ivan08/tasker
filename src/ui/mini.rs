use super::*;
use std::process::Command;
use tasker::lang::tr;

impl App {
    pub fn mini(&mut self) {
        self.views.prefs.mini = true;
        self.views.prefs.size = (480, 78);
        self.page = Page::Performance;
        self.views.all_charts = true;
        self.tasks.columns.clear();
    }
    pub(super) fn launch_mini(&mut self) {
        let run = || {
            let mut command = Command::new(std::env::current_exe()?);
            command.args([
                "--portable",
                "--mini",
                "--lang",
                if tasker::lang::english() { "en" } else { "ru" },
            ]);
            command.args([
                "--interval",
                &self.interval.to_string(),
                "--palette",
                &self.views.prefs.palette.to_string(),
            ]);
            if self.light {
                command.arg("--light");
            }
            command.spawn()
        };
        match run() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.notice(e.to_string(), true),
        }
    }
    pub fn palette(&mut self, n: usize) {
        self.views.prefs.palette = n % 4;
    }

    pub(super) fn draw_mini(&mut self, c: &mut Canvas) {
        let t = c.t;
        let r = c.size;
        c.fill(r, t.surface);
        self.hit(r, Cmd::Window(WindowOp::Drag), "");
        let s = &self.snap.system;
        let gpu = s
            .gpus
            .iter()
            .filter_map(linux::Gpu::activity)
            .reduce(f64::max);
        let net = s.net_rates();
        let col = (r.w - 48) / 5;
        let values = [
            ("CPU", percent(s.cpu.usage), t.blue),
            ("RAM", percent(s.memory.percent()), t.violet),
            ("GPU", gpu.map_or_else(|| NA.into(), percent), t.pink),
            ("↓", speed(net.input), t.green),
            ("↑", speed(net.output), t.orange),
        ];
        for (i, (name, value, color)) in values.iter().enumerate() {
            let x = 6 + col * i as i32;
            c.center(rect(x, r.mid() - 25, col, 20), name, 12, *color);
            c.center(rect(x, r.mid() - 4, col, 25), value, 13, t.text);
            c.round(rect(x + 8, r.mid() + 24, col - 16, 2), 1, *color);
        }
        self.tool(
            c,
            rect(r.right() - 36, r.mid() - 15, 30, 30),
            Icon::Close,
            Control::new(tr("Закрыть"), Cmd::Window(WindowOp::Close)),
        );
    }
}

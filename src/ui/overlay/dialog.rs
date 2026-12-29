use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn draw_dialog(&mut self, c: &mut Canvas, dialog: &Dialog) {
        let (area, title) = self.dialog_bounds(dialog);
        let r = self.dialog_header(c, area, title);
        let body = rect(r.x, r.y + 69, r.w, r.h - 134);
        match dialog {
            Dialog::Waiting { .. } => c.left(
                body.with_y(body.y, 30),
                tr("Команда выполняется в фоновом потоке"),
                13,
                c.t.muted,
            ),
            Dialog::Report { lines, .. } => {
                self.report(c, body, lines);
                self.copy_buttons(c, r);
            }
            Dialog::Inspect(d) => {
                self.inspect_body(c, body, d);
                self.copy_buttons(c, r);
            }
            Dialog::Settings => self.settings_panel(c, r, body),
            Dialog::Change(job) => self.change_prompt(c, r, body, job),
            Dialog::Info(page) => self.info_page(c, r, body, *page),
            Dialog::Action {
                description,
                action,
                ..
            } => {
                c.wrap(body, description, 14, c.t.label);
                self.confirm_buttons(c, r, action_button(action));
            }
            Dialog::Disconnect(conn) => {
                disconnect(c, body, conn);
                self.confirm_buttons(c, r, (tr("Разъединить"), true));
            }
            Dialog::Affinity { selected, .. } => {
                self.affinity(c, body, selected);
                self.confirm_buttons(c, r, (tr("Применить"), false));
            }
        }
    }
    fn dialog_bounds<'a>(&self, dialog: &'a Dialog) -> (Rect, &'a str) {
        let (w, h, title) = match dialog {
            Dialog::Waiting { title, .. } => (410, 134, title.as_str()),
            Dialog::Report { title, lines } => (
                report_width(lines),
                148 + lines.len() as i32 * 28,
                title.as_str(),
            ),
            Dialog::Inspect(d) => (932, 710, d.title.as_str()),
            Dialog::Action { title, .. } => (515, 236, title.as_str()),
            Dialog::Disconnect(_) => (530, 230, tr("Разъединить TCP")),
            Dialog::Affinity { .. } => (
                575,
                ((self.snap.system.cores.len() as i32 + 7) / 8) * 41 + 191,
                tr("Назначить ядра CPU"),
            ),
            Dialog::Settings => (584, 402, tr("Настройки")),
            Dialog::Change(job) => (580, 246, job.scope.label()),
            Dialog::Info(page) => page.layout(),
        };
        let w = w.min(self.size.w - 42);
        let h = h.min(self.size.h - 38);
        let area = rect(self.size.cx() - w / 2, self.size.mid() - h / 2, w, h);
        (area, title)
    }
    fn dialog_header(&mut self, c: &mut Canvas, area: Rect, title: &str) -> Rect {
        let t = c.t;
        let r = area.inset(22, 0);
        self.hit(area, Cmd::Nothing, "");
        if self.load_only() {
            // The table, tint, shadow and rounded corners are already in
            // this buffer. Only the opaque interior needs a clean surface.
            c.fill(area.inset(8, 8), t.surface);
        } else {
            shade::tint_around(
                c,
                self.size,
                area,
                (0x030711, if c.t.light { 100 } else { 158 }),
            );
            shadow(c, area);
        }
        c.strong(rect(r.x, r.y + 12, r.w - 52, 35), title, 18, t.text);
        self.tool(
            c,
            rect(r.right() - 27, r.y + 14, 30, 30),
            Icon::Close,
            Control::new(tr("Закрыть · Esc"), Cmd::Dialog(DialogOp::Cancel)),
        );
        c.fill(rect(area.x + 1, r.y + 56, area.w - 2, 1), t.border);
        r
    }
    fn report(&mut self, c: &mut Canvas, body: Rect, lines: &[String]) {
        let t = c.t;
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
    }
    fn copy_buttons(&mut self, c: &mut Canvas, r: Rect) {
        self.button(
            c,
            rect(r.right() - 248, r.bottom() - 54, 127, 33),
            Control::new(
                tr("Скопировать"),
                Cmd::Control(ControlOp::Copy(CopyKind::Inspect)),
            ),
        );
        self.button(
            c,
            rect(r.right() - 111, r.bottom() - 54, 111, 33),
            Control::new(tr("Закрыть"), Cmd::Dialog(DialogOp::Cancel)).active(true),
        );
    }
    fn affinity(&mut self, c: &mut Canvas, body: Rect, selected: &HashSet<u32>) {
        let t = c.t;
        c.left(
            body.with_y(body.y, 30),
            tr("Настройка применяется ко всем потокам"),
            13,
            t.label,
        );
        self.button(
            c,
            rect(body.right() - 125, body.y, 125, 30),
            Control::new(
                if selected.len() == self.snap.system.cores.len() {
                    tr("Снять все")
                } else {
                    tr("Выбрать все")
                },
                Cmd::Process(ProcessOp::AllCpus),
            ),
        );
        let grid = body.with_y(body.y + 42, body.h - 42);
        self.affinity_grid(c, grid, selected);
    }
    fn affinity_grid(&mut self, c: &mut Canvas, grid: Rect, selected: &HashSet<u32>) {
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

    fn info_page(&mut self, c: &mut Canvas, r: Rect, body: Rect, page: InfoPage) {
        match page {
            InfoPage::Help => self.help(c, r, body),
            InfoPage::About => self.about(c, r, body),
        }
    }

    fn help(&mut self, c: &mut Canvas, r: Rect, body: Rect) {
        let t = c.t;
        let shortcuts = [
            (tr("Переключить вкладку"), "Ctrl+1 / 2 / 3 / 4"),
            (tr("Следующая или предыдущая"), "Ctrl+Tab / Ctrl+Shift+Tab"),
            (tr("Поиск, несколько значений через |"), "Ctrl+F"),
            ("cpu:>50   ram:>1G", "user:root   state:zombie"),
            (tr("Пауза и продолжение"), tr("Пробел")),
            (tr("Обновить сейчас"), "F5"),
            (tr("Сведения или переход к процессу"), "Enter"),
            (
                tr("Выбрать несколько процессов"),
                tr("Ctrl / Shift + щелчок"),
            ),
            (tr("Выбрать все строки"), "Ctrl+A"),
            (tr("Скопировать"), "Ctrl+C"),
            (tr("Завершить или разъединить"), "Delete"),
            (tr("Масштаб интерфейса"), "Ctrl+− / + / 0"),
            (tr("Снять выделение или закрыть"), "Esc"),
            (tr("Выйти"), "Ctrl+Q"),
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
            Control::new(tr("Закрыть"), Cmd::Dialog(DialogOp::Cancel)).active(true),
        );
    }
    fn confirm_buttons(&mut self, c: &mut Canvas, r: Rect, (button, destructive): (&str, bool)) {
        self.button(
            c,
            rect(r.right() - 258, r.bottom() - 53, 102, 34),
            Control::new(tr("Отмена"), Cmd::Dialog(DialogOp::Cancel)),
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

impl InfoPage {
    fn layout(self) -> (i32, i32, &'static str) {
        match self {
            Self::Help => (600, 557, tr("Горячие клавиши")),
            Self::About => (470, 296, tr("О приложении")),
        }
    }
}

fn action_button(action: &Action) -> (&'static str, bool) {
    match action {
        Action::Kill | Action::Terminate => (tr("Завершить"), true),
        Action::Suspend => (tr("Приостановить"), true),
        Action::Resume => (tr("Продолжить"), false),
        _ => (tr("Применить"), false),
    }
}
fn disconnect(c: &mut Canvas, body: Rect, conn: &Connection) {
    let t = c.t;
    let text = tasker::local_format!(
        "{}    →    {}\nБудет закрыто только это соединение. Требуется право CAP_NET_ADMIN. Приложение может подключиться заново.",
        "{}    →    {}\nOnly this connection will close. Requires CAP_NET_ADMIN. The application may reconnect.",
        conn.id.local,
        conn.id.remote
    );
    c.wrap(body, &text, 14, t.label);
}

impl App {
    fn change_prompt(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        body: Rect,
        job: &crate::manager::Request,
    ) {
        if let Some((action, id)) = &job.change {
            c.wrap(body, &format!("{} · {id} ?", action.label()), 14, c.t.label);
            self.confirm_buttons(c, r, (action.label(), true));
        }
    }
}

fn report_width(lines: &[String]) -> i32 {
    let longest = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or_default();
    (longest.min(112) as i32 * 8 + 70).clamp(618, 960)
}

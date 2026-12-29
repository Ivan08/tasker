use super::*;
use tasker::lang::tr;

impl App {
    pub(in crate::ui) fn processes(&mut self, c: &mut Canvas, r: Rect) {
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
        self.process_bar(c, bar);
        let top = bar.bottom();
        c.fill(rect(area.x + 1, top, area.w - 2, 1), t.border);
        let body = rect(area.x + 1, top + 1, area.w - 2, area.bottom() - top - 6);
        if self.tasks.view == View::Map {
            self.treemap(c, body.inset(6, 5));
        } else {
            self.process_table(c, body);
        }
        if show {
            let sidebar = r.with_x(r.right() - detail_w, detail_w);
            self.detail_panel(c, sidebar);
        }
    }

    fn process_bar(&mut self, c: &mut Canvas, bar: Rect) {
        let t = c.t;
        let groups = self.tasks.view;
        self.process_title(c, bar);
        let x = bar.right() - 10;
        if !self.tasks.selected.is_empty() {
            self.selection_controls(c, bar, x);
        } else if matches!(groups, View::Apps | View::Tree | View::Users) {
            self.button(
                c,
                rect(x - 214, bar.mid() - 14, 104, 28),
                Control::new(tr("Раскрыть"), Cmd::Task(TaskOp::AllBranches(true))),
            );
            self.button(
                c,
                rect(x - 104, bar.mid() - 14, 104, 28),
                Control::new(tr("Свернуть"), Cmd::Task(TaskOp::AllBranches(false))),
            );
        } else if groups != View::Map {
            c.right(
                rect(x - 325, bar.y, 315, bar.h),
                if bar.w < 520 {
                    tr("Двойной щелчок · графики")
                } else {
                    tr("Двойной щелчок открывает графики процесса")
                },
                12,
                t.muted,
            );
        }
    }
    fn process_title(&self, c: &mut Canvas, bar: Rect) {
        let groups = self.tasks.view;
        let title = match groups {
            View::Apps => tr("Приложения"),
            View::Users => tr("Пользователи"),
            View::Tree if bar.w < 480 => tr("Дерево"),
            View::Tree => tr("Дерево процессов"),
            View::List => tr("Процессы"),
            View::Map => tr("Распределение"),
        };
        let count = if matches!(groups, View::Apps | View::Map | View::Users) {
            self.tasks.rows.iter().filter(|r| r.depth == 0).count()
        } else {
            self.tasks.matched
        };
        section(c, bar, title, count);
    }
    fn selection_controls(&mut self, c: &mut Canvas, bar: Rect, mut x: i32) {
        x -= 32;
        self.tool(
            c,
            rect(x, bar.mid() - 15, 30, 30),
            Icon::More,
            Control::new(
                tr("Действия с процессом"),
                Cmd::Window(WindowOp::Menu(MenuKind::Task)),
            ),
        );
        x -= 110;
        self.danger(
            c,
            rect(x, bar.mid() - 14, 103, 28),
            tr("Завершить"),
            Cmd::Process(ProcessOp::Action(Request::Terminate)),
        );
        if let Some(key) = self.single_key() {
            self.process_links(c, bar, x, key);
        } else {
            c.right(
                rect(x - 175, bar.y, 160, bar.h),
                &tasker::local_format!("Выбрано  {}", "Selected  {}", self.tasks.selected.len()),
                12,
                c.t.accent,
            );
        }
    }
    fn process_links(&mut self, c: &mut Canvas, bar: Rect, mut x: i32, key: ProcessKey) {
        x -= 35;
        self.tool(
            c,
            rect(x, bar.mid() - 15, 30, 30),
            Icon::Info,
            Control::new(
                tr("Графики и сведения · Enter"),
                Cmd::Dialog(DialogOp::Inspect),
            ),
        );
        x -= 34;
        self.tool(
            c,
            rect(x, bar.mid() - 15, 30, 30),
            Icon::Network,
            Control::new(
                tr("Подключения процесса"),
                Cmd::Socket(SocketOp::JumpSockets(key)),
            ),
        );
    }
}

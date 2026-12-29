use super::*;
use tasker::lang::tr;

impl App {
    pub fn press(&mut self, button: u32, mods: Mods) {
        self.dirty = true;
        self.input.tooltip = false;
        let now = Instant::now();
        self.input.last_move = now;
        if button == 1
            && let Some(edge) = self.edge()
        {
            self.out.push(WindowCmd::Resize(edge));
            return;
        }
        let last = self.input.last_click.take().filter(|click| {
            button == 1 && now.duration_since(click.at) < Duration::from_millis(365)
        });
        if last
            .as_ref()
            .is_some_and(|first| self.repeat_process_click(first, mods))
        {
            self.open_inspect();
            return;
        }
        let Some(i) = self.hovered() else {
            self.menu = None;
            self.searching = false;
            self.search_all = false;
            return;
        };
        let hit = &self.hits[i];
        if !self.ready && hit.cmd.needs_snapshot() {
            return;
        }
        let (cmd, rect) = (hit.cmd.clone(), hit.rect);
        let twice = button == 1 && self.record_click(&cmd, mods, last);
        match (cmd, button) {
            (Cmd::Scrollbar(id), _) => self.begin_scroll(id),
            (cmd, 3) if self.dialog.is_none() => self.context_menu(cmd),
            (cmd, 1) => self.primary_click(cmd, rect, mods, twice),
            _ => {}
        }
    }
    fn record_click(&mut self, cmd: &Cmd, mods: Mods, last: Option<Click>) -> bool {
        let process = self.clicked_process(cmd, mods);
        if last.is_some_and(|click| click.cmd == *cmd && click.process == process) {
            return true;
        }
        self.input.last_click = Some(Click {
            at: self.input.last_move,
            cmd: cmd.clone(),
            point: self.input.pointer,
            process,
        });
        false
    }

    // Opening the sidebar can move the original row, a treemap tile
    // or even a button under the pointer. Check the original identity
    // first, including if the second press falls in the new gutter.
    fn repeat_process_click(&self, first: &Click, mods: Mods) -> bool {
        let Some(key) = first.process else {
            return false;
        };
        self.dialog.is_none()
            && self.menu.is_none()
            && !mods.shift
            && !mods.ctrl
            && self.single_key() == Some(key)
            && first.point.0.abs_diff(self.input.pointer.0) <= 5
            && first.point.1.abs_diff(self.input.pointer.1) <= 5
    }
    fn clicked_process(&self, cmd: &Cmd, mods: Mods) -> Option<ProcessKey> {
        match *cmd {
            Cmd::Task(TaskOp::Row(i)) if !mods.shift && !mods.ctrl => self
                .tasks
                .rows
                .get(i)
                .filter(|row| row.count() == 1 && !row.user_group())
                .map(|row| self.snap.processes[row.index].key),
            _ => None,
        }
    }
    fn context_menu(&mut self, cmd: Cmd) {
        if self.is_mini() {
            return;
        }
        self.menu = None;
        let kind = match cmd {
            Cmd::Task(TaskOp::Row(i)) => {
                let Some(row) = self.tasks.rows.get(i) else {
                    return;
                };
                if !row.indices().all(|index| {
                    self.tasks
                        .selected
                        .contains(&self.snap.processes[index].key)
                }) {
                    self.select_task(i, Mods::default());
                }
                MenuKind::Task
            }
            Cmd::Socket(SocketOp::Connection(i)) => {
                self.select_socket(i);
                MenuKind::Socket
            }
            Cmd::Task(TaskOp::Sort(_)) => MenuKind::Columns,
            Cmd::Socket(SocketOp::SortSocket(SocketColumn::Protocol)) => MenuKind::Protocol,
            Cmd::Socket(SocketOp::SortSocket(SocketColumn::State)) => MenuKind::State,
            Cmd::Plot(PlotOp::Chart) => MenuKind::Device,
            _ => MenuKind::Options,
        };
        self.searching = false;
        self.open_menu(kind, self.input.pointer.0, self.input.pointer.1);
    }
    fn primary_click(&mut self, cmd: Cmd, rect: Rect, mods: Mods, twice: bool) {
        if !matches!(
            cmd,
            Cmd::Control(ControlOp::Search) | Cmd::Control(ControlOp::Clear)
        ) {
            self.searching = false;
            self.search_all = false;
        }
        if self.menu.is_some()
            && let Cmd::Window(WindowOp::Menu(kind)) = cmd
        {
            self.open_submenu(kind);
            return;
        }
        if cmd != Cmd::Nothing {
            self.menu = None;
        }
        match cmd {
            Cmd::Window(WindowOp::Menu(kind)) => self.open_menu(kind, rect.x, rect.bottom() + 4),
            // A double click is one toggle, just like a single click.
            Cmd::Window(WindowOp::Drag) if twice => {}
            Cmd::Task(TaskOp::Row(i)) => self.click_task(i, mods, twice),
            Cmd::Socket(SocketOp::Connection(i)) => self.click_connection(i, twice),
            Cmd::Control(ControlOp::Search) => self.click_search(rect, twice),
            _ => self.execute(cmd),
        }
    }

    fn click_task(&mut self, i: usize, mods: Mods, twice: bool) {
        let process = self.clicked_process(&Cmd::Task(TaskOp::Row(i)), mods);
        if twice && process.is_some() && self.single_key() == process {
            self.open_inspect();
        } else if twice
            && self.tasks.rows.get(i).is_some_and(|r| r.group.is_some())
            && self.tasks.view != View::Map
        {
            self.execute(Cmd::Task(TaskOp::Expand(i)));
        } else {
            self.select_task(i, mods);
            if twice && self.tasks.view == View::Map {
                self.open_map_group(i);
            }
        }
    }
    fn open_map_group(&mut self, i: usize) {
        if let Some(group) = self.tasks.rows.get(i).and_then(|r| r.group.clone()) {
            self.tasks.open.insert(group.clone());
            self.tasks.view = View::Apps;
            self.rebuild();
            if let Some(row) = self
                .tasks
                .rows
                .iter()
                .position(|r| r.group.as_ref() == Some(&group))
            {
                self.scroll
                    .insert(Scroll::Tasks, (row as i32 * ROW - ROW).max(0));
            }
        }
    }
    fn click_connection(&mut self, i: usize, twice: bool) {
        self.select_socket(i);
        if twice {
            if let Some(key) = self
                .net
                .selected(&self.snap)
                .and_then(|v| v.owners.first())
                .copied()
            {
                self.jump(key);
            } else {
                self.notice(tr("Владелец сокета недоступен"), false);
            }
        }
    }
}

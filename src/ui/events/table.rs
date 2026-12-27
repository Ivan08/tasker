use super::*;

impl App {
    pub(super) fn table_command(&mut self, command: TableOp) {
        match command {
            TableOp::Mine => {
                if self.page == Page::Connections {
                    self.net.mine = !self.net.mine;
                } else {
                    self.tasks.mine = !self.tasks.mine;
                }
                self.on_query();
            }
            TableOp::HideSystem => {
                if self.page == Page::Connections {
                    self.net.owned = !self.net.owned;
                } else {
                    self.tasks.hide_kernel = !self.tasks.hide_kernel;
                }
                self.on_query();
            }
            TableOp::Freeze => {
                self.views.pause_sort = !self.views.pause_sort;
                self.rebuild();
            }
            TableOp::Pin => self.pin_selection(),
            TableOp::Deselect => self.deselect(),
            TableOp::ShiftColumns(next) => self.shift_columns(next),
            TableOp::ToggleOverview => self.views.overview = !self.views.overview,
        }
    }
    pub(super) fn task_command(&mut self, command: TaskOp) {
        match command {
            TaskOp::View(view) => {
                self.tasks.set_view(view);
                self.scroll.remove(&Scroll::Tasks);
                self.rebuild();
            }
            TaskOp::MapCpu => self.tasks.map_cpu = !self.tasks.map_cpu,
            TaskOp::Details => self.toggle_details(),
            TaskOp::Column(col) => self.toggle_column(col),
            TaskOp::AllBranches(expand) => {
                self.tasks.all_branches(&self.snap.processes, expand);
                self.rebuild();
            }
            TaskOp::Sort(col) => {
                self.tasks.sort(col);
                self.scroll.remove(&Scroll::Tasks);
                self.rebuild();
            }
            TaskOp::Row(i) => self.select_task(i, Mods::default()),
            TaskOp::Expand(i) => {
                if let Some(g) = self.tasks.rows.get(i).and_then(|r| r.group.clone()) {
                    self.tasks.toggle(g);
                    self.rebuild();
                }
            }
        }
    }
    pub(super) fn socket_command(&mut self, command: SocketOp) {
        match command {
            SocketOp::Connection(i) => self.select_socket(i),
            SocketOp::SocketGroup(i) => self.toggle_socket_group(i),
            SocketOp::SocketPath => self.toggle_path(),
            SocketOp::JumpSockets(key) => self.show_sockets(key),
            SocketOp::SortSocket(col) => {
                self.net.sort(col);
                self.scroll.remove(&Scroll::Sockets);
                self.rebuild();
            }
            SocketOp::GroupSockets => {
                self.net.grouped = !self.net.grouped;
                self.scroll.remove(&Scroll::Sockets);
                self.rebuild();
            }
            SocketOp::Proto(v) => {
                self.net.protocol = v;
                self.on_query();
            }
            SocketOp::State(v) => {
                self.net.state = v;
                self.on_query();
            }
        }
    }
    fn pin_selection(&mut self) {
        if self.page == Page::Processes {
            self.tasks.toggle_pin();
            self.scroll.remove(&Scroll::Tasks);
        } else if let Some(id) = self.net.selected {
            if !self.net.pinned.remove(&id) {
                self.net.pinned.insert(id);
            }
            self.scroll.remove(&Scroll::Sockets);
        }
        self.rebuild();
    }

    fn deselect(&mut self) {
        self.input.last_click = None;
        self.tasks.clear();
        self.views.drawer = false;
        self.history.set_process(None);
        self.scroll.remove(&Scroll::Details);
        self.net.selected = None;
        self.net.focused_group = None;
    }

    fn shift_columns(&mut self, next: bool) {
        let (i, len) = if self.page == Page::Processes {
            (0, self.tasks.columns.len())
        } else {
            (1, self.net.columns().len())
        };
        let start = &mut self.views.first_column[i];
        *start = if next {
            (*start + 1) % len.saturating_sub(1).max(1)
        } else {
            start.saturating_sub(1)
        };
    }

    fn toggle_details(&mut self) {
        if self.size.w >= 1002 {
            self.views.details = !self.views.details;
        } else {
            self.views.drawer = !self.views.drawer;
        }
    }

    fn toggle_column(&mut self, col: Column) {
        self.tasks.toggle_column(col);
        self.views.first_column[0] = 0;
        if matches!(col, Column::Tcp | Column::Gpu | Column::GpuMemory) {
            self.refresh = true;
        }
        self.rebuild();
    }

    fn toggle_socket_group(&mut self, i: usize) {
        if let Some(g) = self.net.rows.get(i).and_then(|r| r.group.clone()) {
            self.net.focused_group = Some(g.clone());
            self.net.selected = None;
            if !self.net.open.remove(&g) {
                self.net.open.insert(g);
            }
            self.rebuild();
        }
    }

    fn toggle_path(&mut self) {
        self.net.show_path = !self.net.show_path;
        self.views.first_column[1] = 0;
        if !self.net.show_path && self.net.by == SocketColumn::Path {
            self.net.sort(SocketColumn::Process);
            self.rebuild();
        }
    }

    fn show_sockets(&mut self, key: ProcessKey) {
        self.net.protocol = ProtoFilter::All;
        self.net.state = StateFilter::All;
        self.net.query = format!("pid:{}", key.pid);
        self.net.mine = false;
        self.net.owned = false;
        self.net.grouped = false;
        self.scroll.remove(&Scroll::Sockets);
        self.go(Page::Connections);
    }
}

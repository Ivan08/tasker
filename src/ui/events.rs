use super::*;
use kbvm::syms as k;
use tasker::linux::actions::{affinity, subtree};

impl App {
    fn edge(&self) -> Option<u8> {
        if self.maximized || self.dialog.is_some() || self.menu.is_some() {
            return None;
        }
        let (x, y) = self.input.pointer;
        let (w, h) = (self.size.w, self.size.h);
        if x < 0 || y < 0 {
            return None;
        }
        let n = y < 5;
        let s = y >= h - 5;
        let e = x >= w - 5;
        let w = x < 5;
        if n && w {
            Some(0)
        } else if n && e {
            Some(2)
        } else if s && e {
            Some(4)
        } else if s && w {
            Some(6)
        } else if n {
            Some(1)
        } else if e {
            Some(3)
        } else if s {
            Some(5)
        } else if w {
            Some(7)
        } else {
            None
        }
    }
    pub fn cursor(&self) -> Cursor {
        if let Some(edge) = self.edge() {
            return Cursor::Resize(edge);
        }
        match self
            .input
            .hover
            .and_then(|i| self.hits.get(i))
            .map(|h| &h.cmd)
        {
            Some(Cmd::Search) => Cursor::Text,
            None
            | Some(
                Cmd::Drag
                | Cmd::Nothing
                | Cmd::Row(_)
                | Cmd::Connection(_)
                | Cmd::Chart
                | Cmd::Scrollbar(_),
            ) => Cursor::Default,
            _ => Cursor::Hand,
        }
    }
    pub fn motion(&mut self, x: i32, y: i32) {
        if self.input.pointer == (x, y) {
            return;
        }
        let old_x = self.input.pointer.0;
        self.input.pointer = (x, y);
        if let Some((sx, sy)) = self.input.title_press
            && (x.abs_diff(sx) >= 4 || y.abs_diff(sy) >= 4)
        {
            self.input.title_press = None;
            self.input.last_click = None;
            self.out.push(WindowCmd::Move);
        }
        self.input.last_move = Instant::now();
        if self.input.tooltip {
            self.dirty = true;
            self.input.tooltip = false;
        }
        if let Some((id, y0, start)) = self.input.dragging
            && let Some(&range) = self.ranges.get(&id)
        {
            let (h, _) = self.thumb(id, range);
            let delta = (y - y0) as f64 * range.max as f64 / (range.view - h).max(1) as f64;
            let v = (start + delta.round() as i32).clamp(0, range.max);
            if self.offset(id) != v {
                self.scroll.insert(id, v);
                self.dirty = true;
            }
        }
        let hover = self.hovered();
        if self.input.hover != hover
            || self
                .input
                .hover
                .and_then(|i| self.hits.get(i))
                .is_some_and(|h| {
                    let step = ((self.interval as i32 * h.rect.w) / 180_000).max(1);
                    h.cmd == Cmd::Chart && x / step != old_x / step
                })
        {
            self.input.hover = hover;
            self.dirty = true;
        }
    }
    pub fn leave(&mut self) {
        self.input.pointer = (-1, -1);
        self.input.hover = None;
        self.input.tooltip = false;
        self.dirty = true;
    }
    pub fn release(&mut self) {
        if self.input.title_press.take().is_some()
            && self
                .hovered()
                .is_some_and(|i| self.hits[i].cmd == Cmd::Drag)
        {
            self.out.push(WindowCmd::Maximize);
        }
        self.input.dragging = None;
    }
    pub fn lost_focus(&mut self) {
        self.input.title_press = None;
        self.release();
        self.menu = None;
        self.input.last_click = None;
        self.dirty = true;
    }
    pub fn wheel(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.input.last_click = None;
        let ids = if self.menu.is_some() {
            &[Scroll::Popup][..]
        } else if self.dialog.is_some() {
            &[Scroll::Inspect][..]
        } else {
            &[
                Scroll::Details,
                Scroll::Devices,
                Scroll::Performance,
                Scroll::Tasks,
                Scroll::Sockets,
            ][..]
        };
        for &id in ids {
            let Some(r) = self.ranges.get(&id) else {
                continue;
            };
            if !r.region.contains(self.input.pointer) {
                continue;
            }
            let by = match id {
                Scroll::Tasks | Scroll::Sockets | Scroll::Inspect => 3,
                _ => 1,
            };
            let pos = (self.offset(id) + r.step * delta.clamp(-30, 30) * by).clamp(0, r.max);
            self.scroll.insert(id, pos);
            self.dirty = true;
            self.input.tooltip = false;
            self.input.last_move = Instant::now();
            return;
        }
    }
    pub fn press(&mut self, button: u32, mods: Mods) {
        self.dirty = true;
        self.input.tooltip = false;
        self.input.last_move = Instant::now();
        if button == 1
            && let Some(edge) = self.edge()
        {
            self.out.push(WindowCmd::Resize(edge));
            return;
        }
        let now = Instant::now();
        let last = self.input.last_click.take().filter(|click| {
            button == 1 && now.duration_since(click.at) < Duration::from_millis(365)
        });
        // Opening the sidebar can move the original row, a treemap tile
        // or even a button under the pointer. Check the original identity
        // first, including if the second press falls in the new gutter.
        if let Some(first) = &last
            && let Some(key) = first.process
            && self.dialog.is_none()
            && self.menu.is_none()
            && !mods.shift
            && !mods.ctrl
            && self.single_key() == Some(key)
            && first.point.0.abs_diff(self.input.pointer.0) <= 5
            && first.point.1.abs_diff(self.input.pointer.1) <= 5
        {
            self.open_inspect();
            return;
        }
        let Some(hit) = self.hovered().and_then(|i| self.hits.get(i)).cloned() else {
            self.menu = None;
            self.searching = false;
            self.search_all = false;
            return;
        };
        let cmd = hit.cmd;
        if !self.ready
            && matches!(
                cmd,
                Cmd::Row(_)
                    | Cmd::Expand(_)
                    | Cmd::Connection(_)
                    | Cmd::SocketGroup(_)
                    | Cmd::Action(_)
                    | Cmd::Disconnect
                    | Cmd::Inspect
            )
        {
            return;
        }
        let process = match cmd {
            Cmd::Row(i) if !mods.shift && !mods.ctrl => self
                .tasks
                .rows
                .get(i)
                .filter(|row| row.count() == 1 && !row.user_group())
                .map(|row| self.snap.processes[row.index].key),
            _ => None,
        };
        let twice = last.is_some_and(|click| click.cmd == cmd && click.process == process);
        if !twice && button == 1 {
            self.input.last_click = Some(Click {
                at: now,
                cmd: cmd.clone(),
                point: self.input.pointer,
                process,
            });
        }
        if let Cmd::Scrollbar(id) = cmd
            && let Some(&range) = self.ranges.get(&id)
        {
            let (h, y) = self.thumb(id, range);
            let mut start = self.offset(id);
            if self.input.pointer.1 < y || self.input.pointer.1 > y + h {
                let fraction = (self.input.pointer.1 - range.region.y - h / 2) as f64
                    / (range.view - h).max(1) as f64;
                start = (fraction * range.max as f64).round() as i32;
                start = start.clamp(0, range.max);
                self.scroll.insert(id, start);
            }
            self.input.dragging = Some((id, self.input.pointer.1, start));
            return;
        }
        if button == 3 && self.dialog.is_none() {
            self.menu = None;
            let kind = match cmd {
                Cmd::Row(i) => {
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
                Cmd::Connection(i) => {
                    self.select_socket(i);
                    MenuKind::Socket
                }
                Cmd::Sort(_) => MenuKind::Columns,
                Cmd::SortSocket(SocketColumn::Protocol) => MenuKind::Protocol,
                Cmd::SortSocket(SocketColumn::State) => MenuKind::State,
                Cmd::Chart => MenuKind::Device,
                _ => MenuKind::Options,
            };
            self.searching = false;
            self.open_menu(kind, self.input.pointer.0, self.input.pointer.1);
            return;
        }
        if button != 1 {
            return;
        }
        if !matches!(cmd, Cmd::Search | Cmd::Clear) {
            self.searching = false;
            self.search_all = false;
        }
        if cmd != Cmd::Nothing {
            self.menu = None;
        }
        match cmd {
            Cmd::Menu(kind) => self.open_menu(kind, hit.rect.x, hit.rect.bottom() + 4),
            // A double click is one toggle, just like a single click.
            Cmd::Drag if twice => {}
            Cmd::Row(i) => {
                if twice && process.is_some() && self.single_key() == process {
                    self.open_inspect();
                } else if twice
                    && self.tasks.rows.get(i).is_some_and(|r| r.group.is_some())
                    && self.tasks.view != View::Map
                {
                    self.execute(Cmd::Expand(i));
                } else {
                    self.select_task(i, mods);
                    if twice
                        && self.tasks.view == View::Map
                        && let Some(group) = self.tasks.rows.get(i).and_then(|r| r.group.clone())
                    {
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
            }
            Cmd::Connection(i) => {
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
                        self.notice("Владелец сокета недоступен", false);
                    }
                }
            }
            Cmd::Search => {
                if twice {
                    self.search_all = !self.query().is_empty();
                } else {
                    let x = self.input.pointer.0 - hit.rect.x - 37;
                    let start = self
                        .query()
                        .floor_char_boundary(self.search_start.min(self.query().len()));
                    let mut caret = start;
                    let mut pos = 0.;
                    let mut fonts = self.fonts.take().unwrap();
                    for ch in self.query()[start..].chars() {
                        let width = fonts.advance(ch, 13, self.paint_scale);
                        if pos + width / 2. > x as f32 {
                            break;
                        }
                        pos += width;
                        caret += ch.len_utf8();
                    }
                    self.fonts = Some(fonts);
                    self.search_all = false;
                    self.caret = caret;
                }
                self.searching = true;
            }
            _ => self.execute(cmd),
        }
    }

    fn select_task(&mut self, idx: usize, mods: Mods) {
        self.tasks
            .select(idx, &self.snap.processes, mods.ctrl, mods.shift);
        let selected = self.single_key();
        let changed = self.history.process != selected;
        self.history.set_process(selected);
        if selected.is_some() && !mods.shift && !mods.ctrl {
            if self.size.w >= 1002 {
                self.views.details = true
            } else {
                self.views.drawer = true
            }
            self.history.record_process(&self.snap);
            if changed && !self.paused {
                self.refresh = true;
            }
        }
        self.scroll.remove(&Scroll::Details);
        self.dirty = true;
    }
    fn select_socket(&mut self, idx: usize) {
        if let Some(row) = self.net.rows.get(idx) {
            self.net.focused_group = row.group.clone();
            self.net.selected = row
                .group
                .is_none()
                .then_some(self.snap.connections[row.index].id);
            self.dirty = true;
        }
    }
    fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.ready = false;
            self.frozen = false;
            if page != Page::Processes {
                self.pending_jump = None;
            }
            self.tasks.rows.clear();
            self.net.rows.clear();
            self.refresh = true;
            self.menu = None;
            self.input.last_click = None;
            self.searching = false;
            self.search_all = false;
            self.caret = self.query().len();
            self.dirty = true;
        }
    }
    pub(super) fn jump(&mut self, key: ProcessKey) {
        if self.page != Page::Processes {
            self.pending_jump = Some(key);
            self.go(Page::Processes);
            return;
        }
        let Some(target) = self.snap.process(key) else {
            self.notice("Процесс уже завершён", true);
            return;
        };
        if target.identity.kernel {
            self.tasks.hide_kernel = false;
        }
        self.tasks.query.clear();
        self.caret = 0;
        self.tasks.mine = false;
        self.tasks.set_view(View::List);
        self.rebuild();
        if let Some(index) = self.tasks.row_for(key, &self.snap.processes) {
            self.select_task(index, Mods::default());
            self.scroll
                .insert(Scroll::Tasks, ((index as i32 - 3) * ROW).max(0));
            if self.size.w >= 1002 {
                self.views.details = true;
            } else {
                self.views.drawer = true;
            }
        }
    }

    pub(super) fn execute(&mut self, cmd: Cmd) {
        self.dirty = true;
        match cmd {
            Cmd::Nothing | Cmd::Scrollbar(_) => {}
            Cmd::Close => self.out.push(WindowCmd::Close),
            Cmd::Drag => self.input.title_press = Some(self.input.pointer),
            Cmd::Minimize => self.out.push(WindowCmd::Minimize),
            Cmd::Maximize => self.out.push(WindowCmd::Maximize),
            Cmd::Page(page) => self.go(page),
            Cmd::Search => {
                self.searching = true;
                self.caret = self.query().len();
                self.search_all = self.caret > 0;
            }
            Cmd::Clear => {
                self.query_mut().clear();
                self.caret = 0;
                self.search_all = false;
                self.on_query();
            }
            Cmd::Pause => {
                self.paused = !self.paused;
                if !self.paused {
                    self.refresh = true;
                }
            }
            Cmd::Refresh => self.refresh = true,
            Cmd::Interval(v) => {
                self.interval = v;
                self.refresh = true;
            }
            Cmd::Light => self.light = !self.light,
            Cmd::Help => self.dialog = Some(Dialog::Help),
            Cmd::Menu(kind) => self.open_menu(kind, self.input.pointer.0, self.input.pointer.1),
            Cmd::View(view) => {
                self.tasks.set_view(view);
                self.scroll.remove(&Scroll::Tasks);
                self.rebuild();
            }
            Cmd::MapCpu => self.tasks.map_cpu = !self.tasks.map_cpu,
            Cmd::Mine => {
                if self.page == Page::Connections {
                    self.net.mine = !self.net.mine;
                } else {
                    self.tasks.mine = !self.tasks.mine;
                }
                self.on_query();
            }
            Cmd::HideSystem => {
                if self.page == Page::Connections {
                    self.net.owned = !self.net.owned;
                } else {
                    self.tasks.hide_kernel = !self.tasks.hide_kernel;
                }
                self.on_query();
            }
            Cmd::Freeze => {
                self.views.pause_sort = !self.views.pause_sort;
                self.rebuild();
            }
            Cmd::Pin => {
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
            Cmd::Details => {
                if self.size.w >= 1002 {
                    self.views.details = !self.views.details;
                } else {
                    self.views.drawer = !self.views.drawer;
                }
            }
            Cmd::Deselect => {
                self.input.last_click = None;
                self.tasks.clear();
                self.views.drawer = false;
                self.history.set_process(None);
                self.scroll.remove(&Scroll::Details);
                self.net.selected = None;
                self.net.focused_group = None;
            }
            Cmd::SocketPath => {
                self.net.show_path = !self.net.show_path;
                self.views.first_column[1] = 0;
                if !self.net.show_path && self.net.by == SocketColumn::Path {
                    self.net.sort(SocketColumn::Process);
                    self.rebuild();
                }
            }
            Cmd::AllCharts => {
                self.views.all_charts = !self.views.all_charts;
                self.scroll.remove(&Scroll::Performance);
                self.refresh = !self.paused;
            }
            Cmd::ToggleOverview => self.views.overview = !self.views.overview,
            Cmd::AllBranches(expand) => {
                self.tasks.all_branches(&self.snap.processes, expand);
                self.rebuild();
            }
            Cmd::ShiftColumns(next) => {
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
            Cmd::Column(col) => {
                self.tasks.toggle_column(col);
                self.views.first_column[0] = 0;
                if matches!(col, Column::Tcp | Column::Gpu | Column::GpuMemory) {
                    self.refresh = true;
                }
                self.rebuild();
            }
            Cmd::Sort(col) => {
                self.tasks.sort(col);
                self.scroll.remove(&Scroll::Tasks);
                self.rebuild();
            }
            Cmd::Row(i) => self.select_task(i, Mods::default()),
            Cmd::Expand(i) => {
                if let Some(g) = self.tasks.rows.get(i).and_then(|r| r.group.clone()) {
                    self.tasks.toggle(g);
                    self.rebuild();
                }
            }
            Cmd::Connection(i) => self.select_socket(i),
            Cmd::SocketGroup(i) => {
                if let Some(g) = self.net.rows.get(i).and_then(|r| r.group.clone()) {
                    self.net.focused_group = Some(g.clone());
                    self.net.selected = None;
                    if !self.net.open.remove(&g) {
                        self.net.open.insert(g);
                    }
                    self.rebuild();
                }
            }
            Cmd::SortSocket(col) => {
                self.net.sort(col);
                self.scroll.remove(&Scroll::Sockets);
                self.rebuild();
            }
            Cmd::GroupSockets => {
                self.net.grouped = !self.net.grouped;
                self.scroll.remove(&Scroll::Sockets);
                self.rebuild();
            }
            Cmd::Proto(v) => {
                self.net.protocol = v;
                self.on_query();
            }
            Cmd::State(v) => {
                self.net.state = v;
                self.on_query();
            }
            Cmd::JumpProcess(key) => self.jump(key),
            Cmd::JumpSockets(key) => {
                self.net.protocol = ProtoFilter::All;
                self.net.state = StateFilter::All;
                self.net.query = format!("pid:{}", key.pid);
                self.net.mine = false;
                self.net.owned = false;
                self.net.grouped = false;
                self.scroll.remove(&Scroll::Sockets);
                self.go(Page::Connections);
            }
            Cmd::Disconnect => {
                if let Some(c) = self.net.selected(&self.snap).filter(|c| c.can_disconnect()) {
                    self.dialog = Some(Dialog::Disconnect(c.clone()));
                } else {
                    self.notice("Нужен установленный TCP-сокет", true);
                }
            }
            Cmd::GpuView(view) => {
                self.views.gpu_view = view;
                if view == GpuView::Processes && !self.paused {
                    self.refresh = true;
                }
                self.scroll.remove(&Scroll::Performance);
            }
            Cmd::GpuSort => {
                self.views.gpu_by_load = !self.views.gpu_by_load;
                self.scroll.remove(&Scroll::Performance);
            }
            Cmd::CpuView(view) => {
                self.views.cpu_view = view;
                self.scroll.remove(&Scroll::Performance);
            }
            Cmd::CoreFilter(kind) => {
                self.views.core_filter = if self.views.core_filter == kind {
                    CoreKind::Unknown
                } else {
                    kind
                };
                self.scroll.remove(&Scroll::Performance);
            }
            Cmd::Chart => {
                if self.history.selected == Device::Cpu && self.views.cpu_view != CpuView::Sensors {
                    self.execute(Cmd::CpuView(if self.views.cpu_view == CpuView::Overview {
                        CpuView::Cores
                    } else {
                        CpuView::Overview
                    }));
                }
            }
            Cmd::Kernel => self.views.kernel = !self.views.kernel,
            Cmd::Device(dev) => {
                if self.views.all_charts {
                    self.views.all_charts = false;
                    self.views.gpu_view = GpuView::Overview;
                    self.views.cpu_view = CpuView::Overview;
                }
                if self.page != Page::Performance {
                    self.perf_query.clear();
                    self.views.gpu_view = GpuView::Overview;
                }
                self.history.set_device(dev);
                self.go(Page::Performance);
                if self.want_gpu() {
                    self.refresh = true;
                }
                self.scroll.remove(&Scroll::Performance);
                if let Some(i) = self
                    .devices()
                    .iter()
                    .position(|(k, _)| *k == self.history.selected)
                {
                    self.reveal(Scroll::Devices, i);
                }
            }
            Cmd::Copy(kind) => self.copy(kind),
            Cmd::Inspect => self.open_inspect(),
            Cmd::Smart(id) => self.submit(Work::Smart(id), "Чтение журнала SMART…"),
            Cmd::InspectTab(tab) => self.inspect_tab(tab, false),
            Cmd::Action(request) => self.ask_action(request),
            Cmd::Affinity => {
                let keys = self.selected_keys();
                if let Some(&key) = keys.first() {
                    match affinity(key) {
                        Ok(cpus) => {
                            self.dialog = Some(Dialog::Affinity {
                                keys,
                                selected: cpus.into_iter().collect(),
                            })
                        }
                        Err(e) => self.notice(e.to_string(), true),
                    }
                }
            }
            Cmd::CpuId(cpu) => {
                if let Some(Dialog::Affinity { selected, .. }) = &mut self.dialog
                    && !selected.remove(&cpu)
                {
                    selected.insert(cpu);
                }
            }
            Cmd::AllCpus => {
                if let Some(Dialog::Affinity { selected, .. }) = &mut self.dialog {
                    if selected.len() == self.snap.system.cores.len() {
                        selected.clear();
                    } else {
                        *selected = self.snap.system.cores.iter().map(|c| c.id).collect();
                    }
                }
            }
            Cmd::Confirm => self.confirm(),
            Cmd::Cancel => {
                self.menu = None;
                if matches!(self.dialog.take(), Some(Dialog::Inspect(_))) {
                    self.sync_history_target();
                }
                self.scroll.remove(&Scroll::Inspect);
            }
        }
    }

    fn selected_keys(&self) -> Vec<ProcessKey> {
        self.snap
            .processes
            .iter()
            .filter(|p| self.tasks.selected.contains(&p.key))
            .map(|p| p.key)
            .collect()
    }
    fn ask_action(&mut self, req: Request) {
        let mut keys = self.selected_keys();
        let action = match req {
            Request::Terminate => Action::Terminate,
            Request::Kill => Action::Kill,
            Request::Stop => Action::Suspend,
            Request::Continue => Action::Resume,
            Request::Nice(n) => Action::Nice(n),
            Request::Tree => {
                if keys.len() != 1 {
                    return;
                }
                keys = subtree(&self.snap.processes, keys[0]);
                Action::Terminate
            }
        };
        if keys.is_empty() {
            self.notice("Выберите процесс", true);
            return;
        }
        if keys
            .iter()
            .any(|k| k.pid <= 1 || k.pid == std::process::id())
        {
            self.notice("Снимите выделение с Tasker и PID 1", true);
            return;
        }
        let title = if req == Request::Tree {
            "Завершить дерево процессов".into()
        } else {
            action.label().to_owned()
        };
        let mut targets = keys
            .iter()
            .take(3)
            .filter_map(|&k| self.snap.process(k))
            .map(|p| format!("{} ({})", p.identity.name, p.key.pid))
            .collect::<Vec<_>>()
            .join(", ");
        if keys.len() > 3 {
            targets += &format!(" и ещё {}", keys.len() - 3);
        }
        let note = match &action {
            Action::Nice(n) => format!(
                "Новое значение nice {n}. Для повышения приоритета могут потребоваться дополнительные права."
            ),
            Action::Kill => {
                "SIGKILL немедленно завершит процесс. Несохранённые данные будут потеряны.".into()
            }
            Action::Terminate => {
                "Будет отправлен SIGTERM. Несохранённые данные могут быть потеряны.".into()
            }
            Action::Suspend => "SIGSTOP приостановит выполнение до команды «Продолжить».".into(),
            Action::Resume => "SIGCONT возобновит выполнение остановленных процессов.".into(),
            _ => String::new(),
        };
        let description = format!("Выбрано {} — {targets}\n{note}", keys.len());
        self.dialog = Some(Dialog::Action {
            action,
            keys,
            title,
            description,
        });
    }
    fn confirm(&mut self) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let (action, keys) = match dialog {
            Dialog::Action { action, keys, .. } => (action, keys),
            Dialog::Affinity { keys, selected } => {
                if selected.is_empty() {
                    self.dialog = Some(Dialog::Affinity { keys, selected });
                    self.notice("Выберите хотя бы одно ядро", true);
                    return;
                }
                (Action::Affinity(selected.into_iter().collect()), keys)
            }
            Dialog::Disconnect(conn) => {
                self.submit(Work::Disconnect(conn), "Закрытие соединения…");
                return;
            }
            _ => return,
        };
        self.submit(Work::Apply(action, keys), "Выполнение команды…");
    }
    fn copy(&mut self, kind: CopyKind) {
        let text = match kind {
            CopyKind::Inspect => match &self.dialog {
                Some(Dialog::Inspect(dialog)) => dialog.copy_text(),
                Some(Dialog::Report { lines, .. }) => lines.join("\n"),
                _ => String::new(),
            },
            CopyKind::System => {
                use std::fmt::Write as _;
                let s = &self.snap.system;
                let mut summary = format!(
                    "{} · {}\nLinux {}\n{}\n{}\n{} RAM",
                    s.host.name,
                    s.host.os,
                    s.host.kernel,
                    s.host.model,
                    s.host.cpu,
                    bytes(s.memory.total)
                );
                for g in &s.gpus {
                    let driver = format!("{} {}", g.driver, g.version);
                    let _ = write!(summary, "\nGPU {} · {} · {}", g.model, driver.trim(), g.pci);
                    if let Some(size) = g.vram {
                        let _ = write!(summary, " · {} VRAM", bytes(size));
                    }
                }
                summary
            }
            _ if self.page == Page::Connections => {
                let Some(c) = self.net.selected(&self.snap) else {
                    return;
                };
                match kind {
                    CopyKind::Local => c.id.local.to_string(),
                    CopyKind::Remote => c.id.remote.to_string(),
                    CopyKind::Pid => socket_cell(c, SocketColumn::Pid, &self.snap),
                    CopyKind::Path => socket_cell(c, SocketColumn::Path, &self.snap),
                    _ => self
                        .net
                        .columns()
                        .into_iter()
                        .map(|col| socket_cell(c, col, &self.snap))
                        .collect::<Vec<_>>()
                        .join("\t"),
                }
            }
            _ => {
                let tasks = &self.snap.processes;
                tasks
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| self.tasks.selected.contains(&p.key))
                    .map(|(i, p)| match kind {
                        CopyKind::Name => p.identity.name.clone(),
                        CopyKind::Pid => p.key.pid.to_string(),
                        CopyKind::Path => p.identity.path.clone(),
                        _ => {
                            let row = TaskRow {
                                index: i,
                                pinned: false,
                                group: None,
                                members: vec![],
                                depth: 0,
                                expanded: false,
                                usage: p.usage,
                                threads: p.threads,
                                virtual_size: p.virtual_size,
                            };
                            self.tasks
                                .columns
                                .iter()
                                .map(|&col| row.cell(col, tasks))
                                .collect::<Vec<_>>()
                                .join("\t")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        if text.is_empty() {
            self.notice("Нет доступных данных", true);
        } else {
            self.out.push(WindowCmd::Copy(text));
            self.notice("Скопировано в буфер обмена", false);
        }
    }
    pub fn clipboard_failed(&mut self) {
        self.notice("Буфер обмена недоступен", true);
    }
    fn on_query(&mut self) {
        self.scroll.remove(&match self.page {
            Page::Processes => Scroll::Tasks,
            Page::Performance => Scroll::Devices,
            Page::Connections => Scroll::Sockets,
        });
        self.rebuild();
        if self.page == Page::Performance && self.ready {
            if self.views.all_charts {
                self.scroll.remove(&Scroll::Performance);
                return;
            }
            let devices = self.devices();
            if let Some(i) = devices
                .iter()
                .position(|(id, _)| id == &self.history.selected)
            {
                self.reveal(Scroll::Devices, i);
            } else if let Some((id, _)) = devices.into_iter().next() {
                self.execute(Cmd::Device(id));
            }
        }
    }
    pub fn paste(&mut self, s: &str) {
        if !self.searching {
            return;
        }
        if self.search_all {
            self.query_mut().clear();
            self.caret = 0;
            self.search_all = false;
        }
        let text: String = s
            .chars()
            .filter(|ch| !ch.is_control())
            .take(256usize.saturating_sub(self.query().chars().count()))
            .collect();
        let at = self
            .query()
            .floor_char_boundary(self.caret.min(self.query().len()));
        self.query_mut().insert_str(at, &text);
        self.caret = at + text.len();
        self.on_query();
    }
    fn edit(&mut self, key: Key) {
        if key.mods.ctrl {
            match key.code {
                30 => self.search_all = true, // A
                46 | 45 => {
                    // C / X
                    if self.search_all && !self.query().is_empty() {
                        self.out.push(WindowCmd::Copy(self.query().into()));
                        if key.code == 45 {
                            self.execute(Cmd::Clear);
                        }
                    }
                }
                47 => self.out.push(WindowCmd::Paste),
                _ => {}
            }
            return;
        }
        let at = self
            .query()
            .floor_char_boundary(self.caret.min(self.query().len()));
        let next = at + self.query()[at..].chars().next().map_or(0, char::len_utf8);
        let prev = at
            - self.query()[..at]
                .chars()
                .next_back()
                .map_or(0, char::len_utf8);
        match key.sym {
            k::Left => self.caret = if self.search_all { 0 } else { prev },
            k::Right => {
                self.caret = if self.search_all {
                    self.query().len()
                } else {
                    next
                }
            }
            k::Home => self.caret = 0,
            k::End => self.caret = self.query().len(),
            k::BackSpace | k::Delete => {
                if self.search_all {
                    self.execute(Cmd::Clear);
                } else {
                    let (l, r) = if key.sym == k::BackSpace {
                        (prev, at)
                    } else {
                        (at, next)
                    };
                    self.query_mut().replace_range(l..r, "");
                    self.caret = l;
                    self.on_query();
                }
            }
            k::Return | k::KP_Enter | k::Down => {
                self.searching = false;
                if self.page == Page::Processes && !self.tasks.rows.is_empty() {
                    self.select_task(0, Mods::default());
                }
                if self.page == Page::Connections && !self.net.rows.is_empty() {
                    self.select_socket(0);
                }
                if self.page == Page::Performance
                    && let Some((key, _)) = self.devices().into_iter().next()
                {
                    self.execute(Cmd::Device(key));
                }
            }
            _ => {
                if let Some(ch) = key.ch
                    && !ch.is_control()
                    && !key.mods.alt
                {
                    self.paste(&ch.to_string());
                }
                return;
            }
        }
        self.search_all = false;
    }
    pub fn key(&mut self, key: Key) {
        self.input.last_click = None;
        self.dirty = true;
        self.input.tooltip = false;
        if let Some(menu) = &mut self.menu {
            match key.sym {
                k::Escape => self.menu = None,
                k::Down | k::Up => {
                    let n = menu.items.len();
                    for _ in 0..n {
                        let j = if key.sym == k::Down {
                            (menu.focus.unwrap_or(n - 1) + 1) % n
                        } else {
                            (menu.focus.unwrap_or(0) + n - 1) % n
                        };
                        menu.focus = Some(j);
                        if !menu.items[j].label.is_empty() {
                            break;
                        }
                    }
                }
                k::Return | k::KP_Enter => {
                    if let Some(i) = menu.focus {
                        let cmd = menu.items[i].cmd.clone();
                        self.menu = None;
                        self.execute(cmd);
                    }
                }
                _ => {}
            }
            return;
        }
        let sym = key.sym;
        let ctrl = key.mods.ctrl;
        if let Some(dialog) = &self.dialog {
            match sym {
                k::Escape => self.execute(Cmd::Cancel),
                k::Return | k::KP_Enter
                    if matches!(
                        dialog,
                        Dialog::Action { .. } | Dialog::Disconnect(_) | Dialog::Affinity { .. }
                    ) =>
                {
                    self.execute(Cmd::Confirm)
                }
                k::F5 => {
                    if let Dialog::Inspect(d) = dialog {
                        self.inspect_tab(d.tab, true);
                    }
                }
                k::space if matches!(dialog, Dialog::Inspect(d) if d.tab == ProcessTab::Load) => {
                    self.execute(Cmd::Pause)
                }
                k::Left | k::Right => {
                    if let Dialog::Inspect(d) = dialog {
                        self.execute(Cmd::InspectTab(d.tab.adjacent(sym == k::Right)));
                    }
                }
                k::Up | k::Down | k::Page_Down | k::Page_Up | k::Home | k::End => {
                    self.scroll_keys(Scroll::Inspect, sym)
                }
                _ if ctrl && key.code == 46 => self.copy(CopyKind::Inspect),
                _ => {}
            }
            return;
        }
        if ctrl {
            match key.code {
                2..=4 => {
                    self.go(PAGE_NAMES[(key.code - 2) as usize].0);
                    return;
                }
                15 => {
                    let idx = PAGE_NAMES
                        .iter()
                        .position(|(p, _, _)| *p == self.page)
                        .unwrap_or_default();
                    self.go(PAGE_NAMES[(idx + if key.mods.shift { 2 } else { 1 }) % 3].0);
                    return;
                }
                33 => {
                    self.execute(Cmd::Search);
                    return;
                }
                11..=13 => {
                    self.zoom = match key.code {
                        12 => (self.zoom - 0.1).max(0.7),
                        13 => (self.zoom + 0.1).min(2.),
                        _ => 1.,
                    };
                    return;
                }
                16 => {
                    self.out.push(WindowCmd::Close);
                    return;
                }
                _ => {}
            }
        }
        if sym == k::Escape {
            if !self.query().is_empty() {
                self.execute(Cmd::Clear);
            } else if !self.searching {
                self.execute(Cmd::Deselect);
            }
            self.searching = false;
            self.search_all = false;
            return;
        }
        if sym == k::F5 {
            self.execute(Cmd::Refresh);
            return;
        }
        if sym == k::F1 {
            self.execute(Cmd::Help);
            return;
        }
        if self.searching {
            self.edit(key);
            return;
        }
        if ctrl && key.code == 47 {
            self.execute(Cmd::Search);
            self.out.push(WindowCmd::Paste);
            return;
        }
        if !self.ready {
            return;
        }
        if ctrl && key.code == 46 {
            self.copy(CopyKind::Rows);
            return;
        }
        if ctrl && key.code == 30 && self.page == Page::Processes {
            self.tasks.select_all(&self.snap.processes);
            return;
        }
        if key.mods.alt && key.code == 18 && self.page == Page::Processes {
            self.ask_action(Request::Terminate);
            return;
        }
        match sym {
            k::space | k::Pause => self.execute(Cmd::Pause),
            k::Delete if self.page == Page::Processes => self.ask_action(Request::Terminate),
            k::Delete if self.page == Page::Connections => self.execute(Cmd::Disconnect),
            k::Return | k::KP_Enter => match self.page {
                Page::Processes => self.open_inspect(),
                Page::Performance => self.execute(Cmd::Chart),
                Page::Connections => {
                    if let Some(i) = self.socket_group_index() {
                        self.execute(Cmd::SocketGroup(i));
                    } else if let Some(&key) =
                        self.net.selected(&self.snap).and_then(|v| v.owners.first())
                    {
                        self.jump(key);
                    }
                }
            },
            k::Left | k::Right if self.page == Page::Connections => {
                if let Some(i) = self.socket_group_index()
                    && self.net.rows[i].expanded != (sym == k::Right)
                {
                    self.execute(Cmd::SocketGroup(i));
                }
            }
            k::Left | k::Right if self.page == Page::Processes => {
                if let Some(i) = self.tasks.focused(&self.snap.processes)
                    && self.tasks.rows[i].expanded != (sym == k::Right)
                {
                    self.execute(Cmd::Expand(i));
                }
            }
            k::Up | k::Down | k::Page_Down | k::Page_Up | k::Home | k::End => self.navigate(key),
            _ => {
                if !ctrl
                    && !key.mods.alt
                    && let Some(ch) = key.ch
                    && !ch.is_control()
                {
                    self.searching = true;
                    self.search_all = false;
                    self.caret = self.query().len();
                    self.paste(&ch.to_string());
                }
            }
        }
    }

    fn reveal(&mut self, id: Scroll, i: usize) {
        let Some(range) = self.ranges.get(&id) else {
            return;
        };
        let target = i as i32 * range.step;
        let prev = self.offset(id);
        let end = prev + (range.view / range.step - 1) * range.step;
        let pos = if target < prev {
            target
        } else if target > end {
            prev + target - end
        } else {
            prev
        };
        self.scroll.insert(id, pos.clamp(0, range.max));
    }
    fn scroll_keys(&mut self, id: Scroll, sym: kbvm::Keysym) {
        if let Some(range) = self.ranges.get(&id) {
            let position = self.offset(id);
            let pos = match sym {
                k::Home => 0,
                k::End => range.max,
                k::Up => position - range.step,
                k::Down => position + range.step,
                k::Page_Up => position - range.view,
                _ => position + range.view,
            };
            self.scroll.insert(id, pos.clamp(0, range.max));
        }
    }
    fn socket_group_index(&self) -> Option<usize> {
        let group = self.net.focused_group.as_ref()?;
        self.net
            .rows
            .iter()
            .position(|r| r.group.as_ref() == Some(group))
    }
    fn navigate(&mut self, key: Key) {
        if !self.ready {
            return;
        }
        let (id, cur, len) = match self.page {
            Page::Processes => (
                Scroll::Tasks,
                self.tasks.focused(&self.snap.processes),
                self.tasks.rows.len(),
            ),
            Page::Performance => {
                let devices = self.devices();
                (
                    Scroll::Devices,
                    devices
                        .iter()
                        .position(|(d, _)| *d == self.history.selected),
                    devices.len(),
                )
            }
            Page::Connections => (
                Scroll::Sockets,
                self.net
                    .selected
                    .and_then(|id| {
                        self.net.rows.iter().position(|r| {
                            r.group.is_none() && self.snap.connections[r.index].id == id
                        })
                    })
                    .or_else(|| self.socket_group_index()),
                self.net.rows.len(),
            ),
        };
        if len == 0 {
            return;
        }
        let step = self
            .ranges
            .get(&id)
            .map_or(5, |r| (r.view / r.step).max(1) as usize);
        let pos = match key.sym {
            k::Home => 0,
            k::End => len - 1,
            k::Up => cur.unwrap_or(0).saturating_sub(1),
            k::Page_Up => cur.unwrap_or(0).saturating_sub(step),
            k::Page_Down => cur.unwrap_or(0) + step,
            _ => cur.map_or(0, |i| i + 1),
        }
        .min(len - 1);
        match self.page {
            Page::Processes => self.select_task(pos, key.mods),
            Page::Performance => self.execute(Cmd::Device(self.devices()[pos].0.clone())),
            Page::Connections => self.select_socket(pos),
        }
        self.reveal(id, pos);
    }
}

use super::*;

impl App {
    pub fn key(&mut self, key: Key) {
        self.input.last_click = None;
        self.dirty = true;
        self.input.tooltip = false;
        if self.is_mini() {
            if key.sym == k::Escape || key.mods.ctrl && key.code == 16 {
                self.out.push(WindowCmd::Close);
            }
            return;
        }
        if self.menu.is_some() {
            self.menu_key(key);
        } else if self.dialog.is_some() {
            self.dialog_key(key);
        } else if !key.mods.ctrl || !self.shortcut(key) {
            self.main_key(key);
        }
    }

    fn menu_key(&mut self, key: Key) {
        let Some(menu) = &mut self.menu else { return };
        let nested = menu.child.is_some();
        let popup = menu.child.as_mut().unwrap_or(&mut menu.root);
        match key.sym {
            k::Escape if nested => menu.child = None,
            k::Escape => self.menu = None,
            k::Down | k::Up => popup.move_focus(key.sym == k::Down),
            k::Return | k::KP_Enter => {
                let Some(i) = popup.focus else { return };
                let cmd = popup.items[i].cmd.clone();
                if let Cmd::Window(WindowOp::Menu(kind)) = cmd {
                    self.open_submenu(kind);
                } else {
                    self.menu = None;
                    self.execute(cmd);
                }
            }
            _ => {}
        }
    }
    fn dialog_key(&mut self, key: Key) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let sym = key.sym;
        match sym {
            k::Escape => self.execute(Cmd::Dialog(DialogOp::Cancel)),
            k::Return | k::KP_Enter
                if matches!(
                    dialog,
                    Dialog::Change(_)
                        | Dialog::Action { .. }
                        | Dialog::Disconnect(_)
                        | Dialog::Affinity { .. }
                ) =>
            {
                self.execute(Cmd::Dialog(DialogOp::Confirm))
            }

            k::Up | k::Down | k::Page_Down | k::Page_Up | k::Home | k::End => {
                self.scroll_keys(Scroll::Inspect, sym)
            }
            k::F5 | k::space | k::Left | k::Right => self.inspector_key(sym),
            _ if key.mods.ctrl && key.code == 46 => self.copy(CopyKind::Inspect),
            _ => {}
        }
    }
    fn inspector_key(&mut self, sym: kbvm::Keysym) {
        let Some(Dialog::Inspect(d)) = &self.dialog else {
            return;
        };
        match sym {
            k::F5 => self.inspect_tab(d.tab, true),
            k::space if d.tab == ProcessTab::Load => self.execute(Cmd::Control(ControlOp::Pause)),
            k::Left | k::Right => self.execute(Cmd::Dialog(DialogOp::InspectTab(
                d.tab.adjacent(sym == k::Right),
            ))),
            _ => {}
        }
    }

    fn shortcut(&mut self, key: Key) -> bool {
        match key.code {
            2..=5 => {
                self.go(page_names()[(key.code - 2) as usize].0);
            }
            15 => {
                let pages = page_names();
                let idx = pages
                    .iter()
                    .position(|(p, _, _)| *p == self.page)
                    .unwrap_or_default();
                let len = pages.len();
                self.go(pages[(idx + if key.mods.shift { len - 1 } else { 1 }) % len].0);
            }
            33 => {
                self.execute(Cmd::Control(ControlOp::Search));
            }
            11 => self.zoom = 1.,
            12 => self.zoom = (self.zoom - 0.1).max(0.7),
            13 => self.zoom = (self.zoom + 0.1).min(2.),
            16 => {
                self.out.push(WindowCmd::Close);
            }

            _ => return false,
        }
        true
    }
    fn main_key(&mut self, key: Key) {
        let sym = key.sym;
        let ctrl = key.mods.ctrl;
        if sym == k::Escape {
            if !self.query().is_empty() {
                self.execute(Cmd::Control(ControlOp::Clear));
            } else if !self.searching {
                self.execute(Cmd::Table(TableOp::Deselect));
            }
            self.searching = false;
            self.search_all = false;
            return;
        }
        if sym == k::F5 {
            self.execute(Cmd::Control(ControlOp::Refresh));
            return;
        }
        if sym == k::F1 {
            self.execute(Cmd::Window(WindowOp::Help));
            return;
        }
        if self.searching {
            self.edit(key);
            return;
        }
        if ctrl && key.code == 47 {
            self.execute(Cmd::Control(ControlOp::Search));
            self.out.push(WindowCmd::Paste);
            return;
        }
        if self.ready {
            self.table_key(key);
        }
    }

    fn table_key(&mut self, key: Key) {
        let ctrl = key.mods.ctrl;
        if ctrl && key.code == 46 && self.page != Page::Services {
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
        self.table_action(key);
    }
    fn table_action(&mut self, key: Key) {
        let sym = key.sym;
        match sym {
            k::space | k::Pause => self.execute(Cmd::Control(ControlOp::Pause)),
            k::Delete if self.page == Page::Processes => self.ask_action(Request::Terminate),
            k::Delete if self.page == Page::Connections => {
                self.execute(Cmd::Dialog(DialogOp::Disconnect))
            }
            k::Return | k::KP_Enter => self.activate_row(),
            k::Left | k::Right => self.expand_row(sym == k::Right),
            k::Up | k::Down | k::Page_Down | k::Page_Up | k::Home | k::End => self.navigate(key),
            _ => self.type_search(key),
        }
    }

    fn expand_row(&mut self, open: bool) {
        match self.page {
            Page::Connections => {
                if let Some(i) = self.socket_group_index()
                    && self.net.rows[i].expanded != open
                {
                    self.execute(Cmd::Socket(SocketOp::SocketGroup(i)));
                }
            }
            Page::Processes => {
                if let Some(i) = self.tasks.focused(&self.snap.processes)
                    && self.tasks.rows[i].expanded != open
                {
                    self.execute(Cmd::Task(TaskOp::Expand(i)));
                }
            }
            Page::Services => self.adjacent_scope(open),
            Page::Performance => {}
        }
    }
    fn activate_row(&mut self) {
        match self.page {
            Page::Services => {}
            Page::Processes => self.open_inspect(),
            Page::Performance => self.execute(Cmd::Plot(PlotOp::Chart)),
            Page::Connections => {
                if let Some(i) = self.socket_group_index() {
                    self.execute(Cmd::Socket(SocketOp::SocketGroup(i)));
                } else if let Some(&key) =
                    self.net.selected(&self.snap).and_then(|v| v.owners.first())
                {
                    self.jump(key);
                }
            }
        }
    }
    fn type_search(&mut self, key: Key) {
        if !key.mods.ctrl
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

impl Popup {
    fn move_focus(&mut self, down: bool) {
        let n = self.items.len();
        for _ in 0..n {
            let j = if down {
                (self.focus.unwrap_or(n - 1) + 1) % n
            } else {
                (self.focus.unwrap_or(0) + n - 1) % n
            };
            self.focus = Some(j);
            if !self.items[j].label.is_empty() {
                break;
            }
        }
    }
}

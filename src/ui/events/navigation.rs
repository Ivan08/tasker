use super::*;

impl App {
    pub(super) fn scroll_keys(&mut self, id: Scroll, sym: kbvm::Keysym) {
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
    pub(super) fn socket_group_index(&self) -> Option<usize> {
        let group = self.net.focused_group.as_ref()?;
        self.net
            .rows
            .iter()
            .position(|r| r.group.as_ref() == Some(group))
    }

    fn focus(&self) -> (Scroll, Option<usize>, usize) {
        match self.page {
            Page::Services => (Scroll::Services, None, 0),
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
        }
    }
    pub(super) fn navigate(&mut self, key: Key) {
        if !self.ready {
            return;
        }
        if self.page == Page::Services {
            self.scroll_keys(Scroll::Services, key.sym);
            return;
        }
        let (id, cur, len) = self.focus();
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
        self.focus_row(pos, key.mods);
        self.reveal(id, pos);
    }
    fn focus_row(&mut self, pos: usize, mods: Mods) {
        match self.page {
            Page::Services => {}
            Page::Processes => self.select_task(pos, mods),
            Page::Performance => self.select_device(self.devices()[pos].0.clone()),
            Page::Connections => self.select_socket(pos),
        }
    }
}

use super::*;

impl App {
    pub(super) fn on_query(&mut self) {
        self.scroll.remove(&match self.page {
            Page::Services => Scroll::Services,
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
                self.select_device(id);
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

    pub(super) fn clear_query(&mut self) {
        self.query_mut().clear();
        self.caret = 0;
        self.search_all = false;
        self.on_query();
    }

    pub(super) fn edit(&mut self, key: Key) {
        if key.mods.ctrl {
            self.edit_shortcut(key.code);
            return;
        }
        let (prev, at, next) = self.boundaries();
        match key.sym {
            k::Left => self.caret = self.move_caret(prev, 0),
            k::Right => self.caret = self.move_caret(next, self.query().len()),
            k::Home => self.caret = 0,
            k::End => self.caret = self.query().len(),

            k::BackSpace | k::Delete => {
                if key.sym == k::BackSpace {
                    self.erase(prev, at);
                } else {
                    self.erase(at, next);
                }
            }
            k::Return | k::KP_Enter | k::Down => self.first_match(),
            _ => {
                self.type_character(key);
                return;
            }
        }
        self.search_all = false;
    }

    fn move_caret(&self, adjacent: usize, end: usize) -> usize {
        if self.search_all { end } else { adjacent }
    }

    fn boundaries(&self) -> (usize, usize, usize) {
        let at = self
            .query()
            .floor_char_boundary(self.caret.min(self.query().len()));
        let next = at + self.query()[at..].chars().next().map_or(0, char::len_utf8);
        let prev = at
            - self.query()[..at]
                .chars()
                .next_back()
                .map_or(0, char::len_utf8);
        (prev, at, next)
    }

    fn type_character(&mut self, key: Key) {
        if let Some(ch) = key.ch
            && !ch.is_control()
            && !key.mods.alt
        {
            self.paste(&ch.to_string());
        }
    }
    fn erase(&mut self, l: usize, r: usize) {
        if self.search_all {
            self.clear_query();
            return;
        }
        self.query_mut().replace_range(l..r, "");
        self.caret = l;
        self.on_query();
    }
    fn first_match(&mut self) {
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
            self.select_device(key);
        }
    }

    fn edit_shortcut(&mut self, code: u32) {
        match code {
            30 => self.search_all = true, // A
            46 | 45 => {
                // C / X
                if self.search_all && !self.query().is_empty() {
                    self.out.push(WindowCmd::Copy(self.query().into()));
                    if code == 45 {
                        self.clear_query();
                    }
                }
            }
            47 => self.out.push(WindowCmd::Paste),
            _ => {}
        }
    }
}

impl App {
    pub(super) fn click_search(&mut self, rect: Rect, twice: bool) {
        if twice {
            self.search_all = !self.query().is_empty();
        } else {
            let x = self.input.pointer.0 - rect.x - 37;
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
}

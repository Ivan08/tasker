use super::*;

impl State {
    pub(super) fn outputs(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        for command in std::mem::take(&mut self.rt.app.out) {
            match command {
                WindowCmd::Close => self.running = false,
                WindowCmd::Minimize => self.shell.top.set_minimized(),

                WindowCmd::Maximize => self.maximize(),
                WindowCmd::Move => {
                    if let Some(seat) = &self.shell.seat {
                        self.shell.top._move(seat, self.last_serial);
                    }
                }

                WindowCmd::Resize(edge) => self.resize(edge),
                WindowCmd::Copy(text) => self.copy(text, qh),
                WindowCmd::Paste => self.paste()?,
            }
        }
        self.update_cursor(qh)
    }

    fn maximize(&self) {
        if self.rt.app.maximized {
            self.shell.top.unset_maximized();
        } else {
            self.shell.top.set_maximized();
        }
    }

    fn resize(&self, edge: u8) {
        if let Some(seat) = &self.shell.seat {
            use xdg_toplevel::ResizeEdge::*;
            let dirs = [
                TopLeft,
                Top,
                TopRight,
                Right,
                BottomRight,
                Bottom,
                BottomLeft,
                Left,
            ];
            self.shell
                .top
                .resize(seat, self.last_serial, dirs[edge as usize]);
        }
    }

    fn update_cursor(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        let Some(serial) = self.pointer_serial else {
            return Ok(());
        };
        let cursor = self.rt.app.cursor();
        if self.cursor == Some(cursor) {
            return Ok(());
        }
        self.cursor = Some(cursor);
        if let Some(device) = &self.device {
            device.set_shape(serial, cursor_shape(cursor));
        } else if let Some(p) = &self.pointer {
            // Old compositors do not advertise cursor-shape. An embedded arrow
            // keeps pointing devices usable even with no icon theme installed.
            if self.fallback_cursor.is_none() {
                let surf = self.shell.compositor.create_surface(qh, ());
                let mut buf = Buffer::new(&self.shell.shm, (24, 24), qh, true)?;
                ui::draw_cursor(buf.map.bytes());
                surf.attach(Some(&buf.object), 0, 0);
                surf.damage(0, 0, 24, 24);
                surf.commit();
                self.fallback_cursor = Some((surf, buf));
            }
            if let Some((surf, _)) = &self.fallback_cursor {
                p.set_cursor(serial, Some(surf), 2, 2);
            }
        }
        Ok(())
    }
}

fn cursor_shape(cursor: Cursor) -> wp_cursor_shape_device_v1::Shape {
    use wp_cursor_shape_device_v1::Shape;
    match cursor {
        Cursor::Default => Shape::Default,
        Cursor::Hand => Shape::Pointer,
        Cursor::Text => Shape::Text,
        Cursor::Resize(idx) => [
            Shape::NwResize,
            Shape::NResize,
            Shape::NeResize,
            Shape::EResize,
            Shape::SeResize,
            Shape::SResize,
            Shape::SwResize,
            Shape::WResize,
        ][idx as usize],
    }
}

use super::*;

impl State {
    pub(super) fn seat_event(
        &mut self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(cap),
        } = event
        {
            if cap.contains(wl_seat::Capability::Pointer) {
                if self.pointer.is_none() {
                    let pointer = seat.get_pointer(qh, ());
                    self.device = self
                        .shell
                        .shape
                        .as_ref()
                        .map(|m| m.get_pointer(&pointer, qh, ()));
                    self.pointer = Some(pointer);
                }
            } else if let Some(p) = self.pointer.take() {
                if let Some(d) = self.device.take() {
                    d.destroy();
                }
                self.pointer_serial = None;
                p.release();
            }
            if cap.contains(wl_seat::Capability::Keyboard) {
                if self.keyboard.is_none() {
                    self.keyboard = Some(seat.get_keyboard(qh, ()));
                }
            } else if let Some(k) = self.keyboard.take() {
                self.repeat = None;
                k.release();
            }
        }
    }
    fn point(&mut self, x: f64, y: f64) {
        self.rt
            .pointer(x * f64::from(self.scale), y * f64::from(self.scale));
    }

    pub(super) fn pointer_event(&mut self, event: wl_pointer::Event) {
        use wl_pointer::Event;
        match event {
            Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                self.pointer_serial = Some(serial);
                self.cursor = None;
                self.point(surface_x, surface_y);
            }
            Event::Motion {
                surface_x,
                surface_y,
                ..
            } => self.point(surface_x, surface_y),
            Event::Leave { .. } => {
                self.rt.app.leave();
                self.pointer_serial = None;
            }
            Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => self.scroll(value),
            Event::Button {
                serial,
                button,
                state: WEnum::Value(state),
                ..
            } => self.button(serial, button, state),
            _ => {}
        }
    }

    fn scroll(&mut self, value: f64) {
        self.wheel += value;
        if self.wheel.abs() >= 7.0 {
            let steps = (self.wheel / 10.).round() as i32;
            self.wheel -= steps as f64 * 10.;
            self.rt.app.wheel(steps);
        }
    }

    fn button(&mut self, serial: u32, button: u32, state: wl_pointer::ButtonState) {
        self.last_serial = serial;
        match state {
            wl_pointer::ButtonState::Pressed => {
                let code = match button {
                    0x110 => 1,
                    0x111 => 3,
                    0x112 => 2,
                    _ => return,
                };
                self.rt.app.press(code, Mods::from_mask(self.mask));
            }
            wl_pointer::ButtonState::Released => self.rt.app.release(),
            _ => {}
        }
    }
}

use super::*;

delegate_noop!(State:ignore XdgToplevelIconManagerV1);
delegate_noop!(State:ignore XdgToplevelIconV1);
delegate_noop!(State:ignore wl_compositor::WlCompositor);
delegate_noop!(State:ignore wl_shm::WlShm);
delegate_noop!(State:ignore wl_shm_pool::WlShmPool);
delegate_noop!(State:ignore wp_viewporter::WpViewporter);
delegate_noop!(State:ignore wp_viewport::WpViewport);
delegate_noop!(State:ignore wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
delegate_noop!(State:ignore wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(State:ignore wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(State:ignore wl_data_device_manager::WlDataDeviceManager);

// Every wayland-client Dispatch entry point receives six protocol arguments.
// Keep the ABI adapter here and pass only the needed values to typed handlers.
macro_rules! dispatch {
    ($proxy:ty, $data:ty, |$state:tt, $object:tt, $event:tt, $queue:tt| $call:expr $(; $child:ty)?) => {
        impl Dispatch<$proxy, $data> for State {
            $(event_created_child!(State, $proxy, [0 => ($child, ())]);)?
            fn event(
                $state: &mut Self,
                $object: &$proxy,
                $event: <$proxy as Proxy>::Event,
                _: &$data,
                _: &Connection,
                $queue: &QueueHandle<Self>,
            ) {
                $call
            }
        }
    };
}

dispatch!(wl_registry::WlRegistry, GlobalListContents, |_, _, _, _| ());
dispatch!(wl_buffer::WlBuffer, (), |s, b, e, _| s.buffer_event(b, e));
dispatch!(xdg_wm_base::XdgWmBase, (), |_, base, e, _| ping(base, e));
dispatch!(xdg_surface::XdgSurface, (), |s, surface, e, _| s
    .configure(surface, e));
dispatch!(xdg_toplevel::XdgToplevel, (), |s, top, e, _| s
    .toplevel(top, e));
dispatch!(wl_surface::WlSurface, (), |s, surface, e, _| s
    .surface_event(surface, e));
dispatch!(
    wp_fractional_scale_v1::WpFractionalScaleV1,
    (),
    |s, _, e, _| s.fractional_scale(e)
);
dispatch!(wl_seat::WlSeat, (), |s, seat, e, q| s
    .seat_event(seat, e, q));
dispatch!(wl_pointer::WlPointer, (), |s, _, e, _| s.pointer_event(e));
dispatch!(wl_keyboard::WlKeyboard, (), |s, _, e, _| s
    .keyboard_event(e));
dispatch!(wl_data_device::WlDataDevice, (), |s, _, e, _| s.clipboard.selection(e); wl_data_offer::WlDataOffer);
dispatch!(wl_data_offer::WlDataOffer, (), |s, o, e, _| s
    .clipboard
    .offer(o, e));
dispatch!(wl_data_source::WlDataSource, (), |s, source, e, _| s
    .clipboard
    .send(source, e));

fn ping(base: &xdg_wm_base::XdgWmBase, event: xdg_wm_base::Event) {
    if let xdg_wm_base::Event::Ping { serial } = event {
        base.pong(serial);
    }
}

impl State {
    fn buffer_event(&mut self, buf: &wl_buffer::WlBuffer, event: wl_buffer::Event) {
        if let wl_buffer::Event::Release = event
            && let Some(b) = self.buffers.iter_mut().find(|b| b.object == *buf)
        {
            b.held = false;
        }
    }

    fn configure(&mut self, surface: &xdg_surface::XdgSurface, event: xdg_surface::Event) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            self.configured = true;
            self.rt.app.dirty = true;
        }
    }

    fn toplevel(&mut self, top: &xdg_toplevel::XdgToplevel, event: xdg_toplevel::Event) {
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                if width > 0 && height > 0 {
                    self.width = width;
                    self.height = height;
                }

                self.window_state(top, &states);
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } if !self.configured => {
                if width > 0 {
                    self.width = self.width.min(width);
                }
                if height > 0 {
                    self.height = self.height.min(height);
                }
            }
            xdg_toplevel::Event::Close => self.running = false,
            _ => {}
        }
    }

    fn window_state(&mut self, top: &xdg_toplevel::XdgToplevel, states: &[u8]) {
        let has = |v: xdg_toplevel::State| {
            states
                .as_chunks::<4>()
                .0
                .iter()
                .any(|s| u32::from_ne_bytes(*s) == v as u32)
        };
        self.rt.app.maximized =
            has(xdg_toplevel::State::Maximized) || has(xdg_toplevel::State::Fullscreen);
        if top.version() >= 6 {
            self.rt.set_visible(!has(xdg_toplevel::State::Suspended));
        }
    }
    fn surface_event(&mut self, surface: &wl_surface::WlSurface, event: wl_surface::Event) {
        if let wl_surface::Event::PreferredBufferScale { factor } = event
            && self.shell.surface == *surface
            && self.shell.viewport.is_none()
        {
            self.scale = factor.clamp(1, 6) as f32;
            self.rt.app.dirty = true;
        }
    }

    fn fractional_scale(&mut self, event: wp_fractional_scale_v1::Event) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            self.scale = (scale as f32 / 120.).clamp(0.5, 6.);
            self.rt.app.dirty = true;
        }
    }
}

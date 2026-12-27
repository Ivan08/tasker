//! Native Wayland client. wayland-client's Rust backend speaks the protocol
//! directly. No libwayland, libxkbcommon, GL or compositor-specific libraries.
use super::{Mapping, Result, lookup};
use crate::runtime::Runtime;
use crate::ui::{self, Cursor, Mods, WindowCmd};
use kbvm::{Keycode, lookup::LookupTable, xkb::Context};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer,
    wl_data_source, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1},
    fractional_scale::v1::client::{wp_fractional_scale_manager_v1, wp_fractional_scale_v1},
    viewporter::client::{wp_viewport, wp_viewporter},
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols::xdg::toplevel_icon::v1::client::{
    xdg_toplevel_icon_manager_v1::XdgToplevelIconManagerV1, xdg_toplevel_icon_v1::XdgToplevelIconV1,
};

struct Buffer {
    object: wl_buffer::WlBuffer,
    map: Mapping,
    size: (u32, u32),
    held: bool,
    current: bool,
}
impl Buffer {
    fn new(
        shm: &wl_shm::WlShm,
        size: (u32, u32),
        qh: &QueueHandle<State>,
        argb: bool,
    ) -> Result<Self> {
        let map = Mapping::new(size.0, size.1)?;
        let pool = shm.create_pool(map.fd.as_fd(), map.len as i32, qh, ());
        let format = if argb {
            wl_shm::Format::Argb8888
        } else {
            wl_shm::Format::Xrgb8888
        };
        let object = pool.create_buffer(
            0,
            size.0 as i32,
            size.1 as i32,
            size.0 as i32 * 4,
            format,
            qh,
            (),
        );
        pool.destroy();
        Ok(Self {
            object,
            map,
            size,
            held: false,
            current: false,
        })
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        self.object.destroy();
    }
}

#[derive(Default)]
struct Clipboard {
    device: Option<wl_data_device::WlDataDevice>,
    manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    offer: Option<wl_data_offer::WlDataOffer>,
    offers: std::collections::HashMap<wl_data_offer::WlDataOffer, String>,
    source: Option<wl_data_source::WlDataSource>,
    value: std::sync::Arc<str>,
    incoming: Option<(UnixStream, Instant, Vec<u8>)>,
}

struct State {
    rt: Runtime,
    running: bool,
    configured: bool,
    width: i32,
    height: i32,
    scale: f32,
    compositor: wl_compositor::WlCompositor,
    surface: wl_surface::WlSurface,
    top: xdg_toplevel::XdgToplevel,
    shm: wl_shm::WlShm,
    viewport: Option<wp_viewport::WpViewport>,
    buffers: Vec<Buffer>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer_serial: Option<u32>,
    last_serial: u32,
    shape: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    device: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    cursor: Option<Cursor>,
    fallback_cursor: Option<(wl_surface::WlSurface, Buffer)>,
    keys: Option<LookupTable>,
    mask: u32,
    group: u32,
    repeat: Option<(u32, Instant)>,
    repeat_rate: i32,
    repeat_delay: i32,
    wheel: f64,
    clipboard: Clipboard,
}

pub(super) fn run(rt: Runtime, conn: Connection, portable: bool) -> Result<()> {
    let (registry, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = registry.bind(&qh, 3..=6, ())?;
    let shm = registry.bind(&qh, 1..=1, ())?;
    let wm: xdg_wm_base::XdgWmBase = registry.bind(&qh, 1..=6, ())?;
    let seat: Option<wl_seat::WlSeat> = registry.bind(&qh, 3..=8, ()).ok();
    let surface = compositor.create_surface(&qh, ());
    let xdg = wm.get_xdg_surface(&surface, &qh, ());
    let top = xdg.get_toplevel(&qh, ());
    let icons = registry
        .bind::<XdgToplevelIconManagerV1, _, _>(&qh, 1..=1, ())
        .ok();
    super::desktop::register(portable, icons.is_some());
    top.set_app_id(super::desktop::ID.into());
    if let Some(manager) = icons {
        let icon = manager.create_icon(&qh, ());
        let mut buffers = Vec::new();
        for size in [32, 64, 128] {
            if let Ok(mut buf) = Buffer::new(&shm, (size, size), &qh, true) {
                ui::draw_icon(buf.map.bytes(), size);
                icon.add_buffer(&buf.object, 1);
                buffers.push(buf);
            }
        }
        if !buffers.is_empty() {
            manager.set_icon(&top, Some(&icon));
        }
        // Per xdg-toplevel-icon-v1, set_icon copies the state. Release
        // buffers only after destroying the immutable icon object.
        icon.destroy();
        drop(buffers);
        manager.destroy();
    }
    top.set_title("Tasker — Диспетчер задач".into());
    top.set_min_size(ui::MIN_WIDTH, ui::MIN_HEIGHT);
    let shape = registry.bind(&qh, 1..=1, ()).ok();
    let viewport = if let (Ok(viewporter), Ok(scale_manager)) = (
        registry.bind::<wp_viewporter::WpViewporter, _, _>(&qh, 1..=1, ()),
        registry.bind::<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, _, _>(
            &qh,
            1..=1,
            (),
        ),
    ) {
        scale_manager.get_fractional_scale(&surface, &qh, ());
        Some(viewporter.get_viewport(&surface, &qh, ()))
    } else {
        None
    };
    let manager: Option<wl_data_device_manager::WlDataDeviceManager> =
        registry.bind(&qh, 1..=3, ()).ok();
    let device = manager
        .as_ref()
        .zip(seat.as_ref())
        .map(|(m, s)| m.get_data_device(s, &qh, ()));
    surface.commit();
    let mut state = State {
        rt,
        running: true,
        configured: false,
        width: ui::START_WIDTH,
        height: ui::START_HEIGHT,
        scale: 1.,
        compositor,
        surface,
        top,
        shm,
        viewport,
        buffers: Vec::new(),
        seat,
        pointer: None,
        keyboard: None,
        pointer_serial: None,
        last_serial: 0,
        shape,
        device: None,
        cursor: None,
        fallback_cursor: None,
        keys: None,
        mask: 0,
        group: 0,
        repeat: None,
        repeat_delay: 450,
        repeat_rate: 25,
        wheel: 0.,
        clipboard: Clipboard {
            device,
            manager,
            ..Default::default()
        },
    };
    while state.running {
        queue.dispatch_pending(&mut state)?;
        if !state.running {
            break;
        }
        state.repeat_key();
        state.read_paste();
        state.rt.tick()?;
        state.outputs(&qh)?;
        state.present(&qh)?;
        let write = match queue.flush() {
            Ok(()) => false,
            Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => true,
            Err(e) => return Err(e.into()),
        };
        if !state.running {
            break;
        }
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let paste = state.clipboard.incoming.as_ref();
        let animation = if state.configured
            && (state.buffers.len() < 2 || state.buffers.iter().any(|b| !b.held))
        {
            state.rt.motion_deadline()
        } else {
            None
        };
        let deadline = state
            .repeat
            .map(|(_, t)| t)
            .into_iter()
            .chain(paste.map(|(_, t, _)| *t))
            .chain(animation)
            .min();
        let ready = state.rt.wait(
            conn.as_fd().as_raw_fd(),
            deadline,
            write,
            paste.map(|(fd, _, _)| fd.as_raw_fd()),
        )?;
        if ready & libc::POLLIN != 0 {
            match guard.read() {
                Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
                Ok(_) => {}
            }
        }
    }
    Ok(())
}

impl State {
    fn present(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        if !self.configured || !self.rt.should_draw() {
            return Ok(());
        }
        let size = (
            (self.width as f32 * self.scale).round().max(1.) as u32,
            (self.height as f32 * self.scale).round().max(1.) as u32,
        );
        self.rt.resize(size.0, size.1, self.scale);
        // Keep at most two frames. A compositor may keep the front buffer
        // until its replacement arrives, even for an idle window.
        self.buffers.retain(|b| b.size == size);
        let index = if let Some(i) = self.buffers.iter().position(|b| !b.held) {
            i
        } else if self.buffers.len() < 2 {
            self.buffers.push(Buffer::new(&self.shm, size, qh, false)?);
            self.buffers.len() - 1
        } else {
            return Ok(());
        };
        let mut damage = vec![];
        if self.rt.app.dirty {
            for b in &mut self.buffers {
                b.current = false
            }
            self.rt.paint(self.buffers[index].map.bytes());
        } else {
            // Alternating wl_shm buffers need the same static pixels. Seed
            // the back buffer once after a full paint, then update charts only.
            if !self.buffers[index].current {
                let (a, b) = self.buffers.split_at_mut(1);
                let (dst, src) = if index == 0 {
                    (&mut a[0], &b[0])
                } else {
                    (&mut b[0], &a[0])
                };
                dst.map.bytes().copy_from_slice(src.map.read_only());
                dst.current = true;
            }
            damage = self
                .rt
                .app
                .animate(self.buffers[index].map.bytes(), size.0, index);
            if damage.is_empty() {
                return Ok(());
            }
        }
        let target = &mut self.buffers[index];
        target.current = true;
        target.held = true;
        if let Some(viewport) = &self.viewport {
            viewport.set_destination(self.width, self.height);
        } else {
            self.surface.set_buffer_scale(self.scale as i32);
        }
        self.surface.attach(Some(&target.object), 0, 0);
        if damage.is_empty() || self.surface.version() < 4 {
            self.surface.damage(0, 0, self.width, self.height);
        } else {
            for r in damage {
                self.surface.damage_buffer(r.x, r.y, r.w, r.h);
            }
        }
        self.surface.commit();
        Ok(())
    }
    fn outputs(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        for command in std::mem::take(&mut self.rt.app.out) {
            match command {
                WindowCmd::Close => self.running = false,
                WindowCmd::Minimize => self.top.set_minimized(),
                WindowCmd::Maximize => {
                    if self.rt.app.maximized {
                        self.top.unset_maximized();
                    } else {
                        self.top.set_maximized();
                    }
                }
                WindowCmd::Move => {
                    if let Some(seat) = &self.seat {
                        self.top._move(seat, self.last_serial);
                    }
                }
                WindowCmd::Resize(edge) => {
                    if let Some(seat) = &self.seat {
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
                        self.top.resize(seat, self.last_serial, dirs[edge as usize]);
                    }
                }
                WindowCmd::Copy(text) => {
                    let clip = &mut self.clipboard;
                    if let (Some(manager), Some(device)) = (&clip.manager, &clip.device) {
                        let source = manager.create_data_source(qh, ());
                        source.offer("text/plain;charset=utf-8".into());
                        source.offer("text/plain".into());
                        clip.value = text.into();
                        device.set_selection(Some(&source), self.last_serial);
                        if let Some(old) = clip.source.replace(source) {
                            old.destroy();
                        }
                    } else {
                        self.rt.app.clipboard_failed();
                    }
                }
                WindowCmd::Paste => {
                    let clip = &mut self.clipboard;
                    if let Some(offer) = &clip.offer
                        && let Some(mime) = clip.offers.get(offer)
                    {
                        let (rx, tx) = UnixStream::pair()?;
                        rx.set_nonblocking(true)?;
                        offer.receive(mime.clone(), tx.as_fd());
                        clip.incoming =
                            Some((rx, Instant::now() + Duration::from_secs(2), Vec::new()));
                    } else {
                        self.rt.app.clipboard_failed();
                    }
                }
            }
        }
        let Some(serial) = self.pointer_serial else {
            return Ok(());
        };
        let cursor = self.rt.app.cursor();
        if self.cursor == Some(cursor) {
            return Ok(());
        }
        self.cursor = Some(cursor);
        if let Some(device) = &self.device {
            use wp_cursor_shape_device_v1::Shape;
            let shape = match cursor {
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
            };
            device.set_shape(serial, shape);
        } else if let Some(p) = &self.pointer {
            // Old compositors do not advertise cursor-shape. An embedded arrow
            // keeps pointing devices usable even with no icon theme installed.
            if self.fallback_cursor.is_none() {
                let surf = self.compositor.create_surface(qh, ());
                let mut buf = Buffer::new(&self.shm, (24, 24), qh, true)?;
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
    fn read_paste(&mut self) {
        if let Some((mut rx, deadline, mut data)) = self.clipboard.incoming.take() {
            let mut chunk = [0; 1024];
            loop {
                match rx.read(&mut chunk) {
                    Ok(0) => {
                        self.rt.app.paste(&String::from_utf8_lossy(&data));
                        break;
                    }
                    Ok(n) => {
                        data.extend_from_slice(&chunk[..n]);
                        if data.len() >= 1024 {
                            self.rt.app.paste(&String::from_utf8_lossy(&data));
                            break;
                        }
                    }
                    Err(e)
                        if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                    {
                        self.clipboard.incoming = Some((rx, deadline, data));
                        break;
                    }
                    Err(_) => {
                        self.rt.app.clipboard_failed();
                        break;
                    }
                }
            }
        }
    }
    fn key(&mut self, code: u32) -> bool {
        if let Some(keys) = &self.keys
            && let Some(key) = lookup(keys, Keycode::from_evdev(code), self.group, self.mask)
        {
            let repeat = !key.mods.ctrl
                && !key.mods.alt
                && (matches!(code, 14 | 103 | 105 | 106 | 108 | 104 | 109)
                    || key.ch.is_some_and(|c| !c.is_control() && c != ' '));
            self.rt.app.key(key);
            repeat
        } else {
            false
        }
    }
    fn repeat_key(&mut self) {
        if let Some((code, t)) = self.repeat
            && Instant::now() >= t
        {
            self.repeat = if self.key(code) && self.repeat_rate > 0 {
                Some((
                    code,
                    Instant::now() + Duration::from_millis(1000 / self.repeat_rate as u64),
                ))
            } else {
                None
            };
        }
    }
    fn point(&mut self, x: f64, y: f64) {
        self.rt
            .pointer(x * f64::from(self.scale), y * f64::from(self.scale));
    }
}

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

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_buffer::WlBuffer, ()> for State {
    fn event(
        this: &mut Self,
        buf: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event
            && let Some(b) = this.buffers.iter_mut().find(|b| b.object == *buf)
        {
            b.held = false;
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            base.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        this: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            this.configured = true;
            this.rt.app.dirty = true;
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        this: &mut Self,
        top: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                if width > 0 && height > 0 {
                    this.width = width;
                    this.height = height;
                }
                let has = |v: xdg_toplevel::State| {
                    states
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|s| u32::from_ne_bytes(*s) == v as u32)
                };
                this.rt.app.maximized =
                    has(xdg_toplevel::State::Maximized) || has(xdg_toplevel::State::Fullscreen);
                if top.version() >= 6 {
                    this.rt.set_visible(!has(xdg_toplevel::State::Suspended));
                }
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } if !this.configured => {
                if width > 0 {
                    this.width = this.width.min(width);
                }
                if height > 0 {
                    this.height = this.height.min(height);
                }
            }
            xdg_toplevel::Event::Close => this.running = false,
            _ => {}
        }
    }
}
impl Dispatch<wl_surface::WlSurface, ()> for State {
    fn event(
        this: &mut Self,
        surface: &wl_surface::WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::PreferredBufferScale { factor } = event
            && this.surface == *surface
            && this.viewport.is_none()
        {
            this.scale = factor.clamp(1, 6) as f32;
            this.rt.app.dirty = true;
        }
    }
}
impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for State {
    fn event(
        this: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            this.scale = (scale as f32 / 120.).clamp(0.5, 6.);
            this.rt.app.dirty = true;
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        this: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(cap),
        } = event
        {
            if cap.contains(wl_seat::Capability::Pointer) {
                if this.pointer.is_none() {
                    let pointer = seat.get_pointer(qh, ());
                    this.device = this.shape.as_ref().map(|m| m.get_pointer(&pointer, qh, ()));
                    this.pointer = Some(pointer);
                }
            } else if let Some(p) = this.pointer.take() {
                if let Some(d) = this.device.take() {
                    d.destroy();
                }
                this.pointer_serial = None;
                p.release();
            }
            if cap.contains(wl_seat::Capability::Keyboard) {
                if this.keyboard.is_none() {
                    this.keyboard = Some(seat.get_keyboard(qh, ()));
                }
            } else if let Some(k) = this.keyboard.take() {
                this.repeat = None;
                k.release();
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        this: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_pointer::Event;
        match event {
            Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                this.pointer_serial = Some(serial);
                this.cursor = None;
                this.point(surface_x, surface_y);
            }
            Event::Motion {
                surface_x,
                surface_y,
                ..
            } => this.point(surface_x, surface_y),
            Event::Leave { .. } => {
                this.rt.app.leave();
                this.pointer_serial = None;
            }
            Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => {
                this.wheel += value;
                if this.wheel.abs() >= 7.0 {
                    let steps = (this.wheel / 10.).round() as i32;
                    this.wheel -= steps as f64 * 10.;
                    this.rt.app.wheel(steps);
                }
            }
            Event::Button {
                serial,
                button,
                state: WEnum::Value(state),
                ..
            } => {
                this.last_serial = serial;
                match state {
                    wl_pointer::ButtonState::Pressed => {
                        let code = match button {
                            0x110 => 1,
                            0x111 => 3,
                            0x112 => 2,
                            _ => return,
                        };
                        this.rt.app.press(code, Mods::from_mask(this.mask));
                    }
                    wl_pointer::ButtonState::Released => this.rt.app.release(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
fn read_keymap(file: &File, size: u32) -> io::Result<Vec<u8>> {
    if !(1..=8 * 1024 * 1024).contains(&size) {
        return Err(io::Error::other("Некорректный размер раскладки"));
    }
    // Compositors may pass duplicates of the same memfd to all clients.
    // Always start at offset zero and leave the shared file offset alone.
    let mut bytes = vec![0; size as usize];
    file.read_exact_at(&mut bytes, 0)?;
    Ok(bytes)
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        this: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_keyboard::Event;
        match event {
            Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                let Ok(bytes) = read_keymap(&File::from(fd), size) else {
                    return;
                };
                let mut builder = Context::builder();
                builder.clear();
                builder.enable_environment(false);
                let bytes = bytes.strip_suffix(&[0]).unwrap_or(&bytes);
                match builder.build().keymap_from_bytes(Vec::new(), None, bytes) {
                    Ok(map) => this.keys = Some(map.to_builder().build_lookup_table()),
                    Err(e) => eprintln!("Tasker · ошибка раскладки XKB · {e}"),
                }
            }
            Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                this.group = group;
                this.mask = mods_depressed | mods_latched | mods_locked;
            }
            Event::RepeatInfo { rate, delay } => {
                this.repeat_rate = rate.clamp(0, 100);
                this.repeat_delay = delay.clamp(100, 3000);
            }
            Event::Key {
                key,
                state: WEnum::Value(state),
                serial,
                ..
            } => {
                this.last_serial = serial;
                if state == wl_keyboard::KeyState::Pressed {
                    this.repeat = None;
                    if this.key(key) && this.repeat_rate > 0 {
                        this.repeat = Some((
                            key,
                            Instant::now() + Duration::from_millis(this.repeat_delay as u64),
                        ));
                    }
                } else if this.repeat.is_some_and(|(k, _)| k == key) {
                    this.repeat = None;
                }
            }
            Event::Leave { .. } => {
                this.rt.app.lost_focus();
                this.repeat = None;
                this.mask = 0;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for State {
    event_created_child!(State,wl_data_device::WlDataDevice,[0=>(wl_data_offer::WlDataOffer,())]);
    fn event(
        this: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let clip = &mut this.clipboard;
        match event {
            wl_data_device::Event::Selection { id } => {
                if let Some(old) = clip.offer.take()
                    && Some(&old) != id.as_ref()
                {
                    clip.offers.remove(&old);
                    old.destroy();
                }
                clip.offer = id;
            }
            wl_data_device::Event::Enter {
                id: Some(offer), ..
            } => {
                clip.offers.remove(&offer);
                offer.destroy();
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_data_offer::WlDataOffer, ()> for State {
    fn event(
        this: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && mime_type.to_ascii_lowercase().starts_with("text/plain")
        {
            this.clipboard.offers.insert(offer.clone(), mime_type);
        }
    }
}
impl Dispatch<wl_data_source::WlDataSource, ()> for State {
    fn event(
        this: &mut Self,
        source: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if this.clipboard.source.as_ref() != Some(source) {
            return;
        }
        match event {
            wl_data_source::Event::Send { fd, .. } => {
                let value = this.clipboard.value.clone();
                // A slow paste client must not hold up the main event loop.
                let _ = std::thread::Builder::new()
                    .name("tasker-clipboard".into())
                    .spawn(move || {
                        let mut file = File::from(fd);
                        let _ = file.write_all(value.as_bytes());
                    });
            }
            wl_data_source::Event::Cancelled => {
                this.clipboard.source = None;
                this.clipboard.value = "".into();
                source.destroy();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, SeekFrom};
    #[test]
    fn keymap_read_preserves_shared_offset() {
        let mut file = File::open(std::env::current_exe().unwrap()).unwrap();
        let end = file.seek(SeekFrom::End(0)).unwrap();
        assert_eq!(read_keymap(&file, 4).unwrap(), b"\x7fELF");
        assert_eq!(
            read_keymap(&file.try_clone().unwrap(), 4).unwrap(),
            b"\x7fELF"
        );
        assert_eq!(file.stream_position().unwrap(), end);
        assert!(read_keymap(&file, u32::MAX).is_err());
    }
}

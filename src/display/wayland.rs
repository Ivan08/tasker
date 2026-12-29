//! Native Wayland client. wayland-client's Rust backend speaks the protocol
//! directly. No libwayland, libxkbcommon, GL or compositor-specific libraries.
mod clipboard;
mod event_loop;
mod frame;
mod input;
mod keyboard;
mod outputs;
mod protocol;
mod shell;
use crate::display::{
    Result,
    shared::{Mapping, lookup},
};
use crate::runtime::Runtime;
use crate::ui::{self, Cursor, Mods, WindowCmd};
pub(super) use event_loop::run;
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

    shell: Shell,
    buffers: Vec<Buffer>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer_serial: Option<u32>,
    last_serial: u32,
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

struct Shell {
    compositor: wl_compositor::WlCompositor,
    surface: wl_surface::WlSurface,
    top: xdg_toplevel::XdgToplevel,
    shm: wl_shm::WlShm,
    viewport: Option<wp_viewport::WpViewport>,
    seat: Option<wl_seat::WlSeat>,
    shape: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
}

impl State {
    fn new(rt: Runtime, shell: Shell, clipboard: Clipboard) -> Self {
        Self {
            width: rt.app.initial_size().0,
            height: rt.app.initial_size().1,
            rt,
            running: true,
            configured: false,

            scale: 1.,

            shell,
            buffers: Vec::new(),
            pointer: None,
            keyboard: None,
            pointer_serial: None,
            last_serial: 0,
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

            clipboard,
        }
    }
}

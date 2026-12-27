use super::*;

use crate::display::desktop;
use wayland_client::globals::GlobalList;

impl Shell {
    pub(super) fn bind(
        registry: &GlobalList,
        qh: &QueueHandle<State>,
        portable: bool,
    ) -> Result<Self> {
        let compositor: wl_compositor::WlCompositor = registry.bind(qh, 3..=6, ())?;
        let shm = registry.bind(qh, 1..=1, ())?;
        let wm: xdg_wm_base::XdgWmBase = registry.bind(qh, 1..=6, ())?;
        let seat: Option<wl_seat::WlSeat> = registry.bind(qh, 3..=8, ()).ok();
        let surface = compositor.create_surface(qh, ());
        let xdg = wm.get_xdg_surface(&surface, qh, ());
        let top = xdg.get_toplevel(qh, ());
        let icons = registry
            .bind::<XdgToplevelIconManagerV1, _, _>(qh, 1..=1, ())
            .ok();
        desktop::register(portable, icons.is_some());
        top.set_app_id(desktop::ID.into());

        if let Some(manager) = icons {
            set_icon(manager, &top, &shm, qh);
        }
        top.set_title("Tasker — Диспетчер задач".into());
        top.set_min_size(ui::MIN_WIDTH, ui::MIN_HEIGHT);
        let shape = registry.bind(qh, 1..=1, ()).ok();

        let viewport = viewport(registry, qh, &surface);
        Ok(Self {
            compositor,
            surface,
            top,
            shm,
            viewport,
            seat,
            shape,
        })
    }
}

fn set_icon(
    manager: XdgToplevelIconManagerV1,
    top: &xdg_toplevel::XdgToplevel,
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<State>,
) {
    let icon = manager.create_icon(qh, ());
    let mut buffers = Vec::new();
    for size in [32, 64, 128] {
        if let Ok(mut buf) = Buffer::new(shm, (size, size), qh, true) {
            ui::draw_icon(buf.map.bytes(), size);
            icon.add_buffer(&buf.object, 1);
            buffers.push(buf);
        }
    }
    if !buffers.is_empty() {
        manager.set_icon(top, Some(&icon));
    }
    // Per xdg-toplevel-icon-v1, set_icon copies the state. Release
    // buffers only after destroying the immutable icon object.
    icon.destroy();
    drop(buffers);
    manager.destroy();
}

fn viewport(
    registry: &GlobalList,
    qh: &QueueHandle<State>,
    surface: &wl_surface::WlSurface,
) -> Option<wp_viewport::WpViewport> {
    if let (Ok(viewporter), Ok(scale_manager)) = (
        registry.bind::<wp_viewporter::WpViewporter, _, _>(qh, 1..=1, ()),
        registry.bind::<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, _, _>(
            qh,
            1..=1,
            (),
        ),
    ) {
        scale_manager.get_fractional_scale(surface, qh, ());
        Some(viewporter.get_viewport(surface, qh, ()))
    } else {
        None
    }
}

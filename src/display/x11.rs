//! X11 wire protocol over a RustConnection. For local displays, share the
//! framebuffer via MIT-SHM. For remote displays, send bounded PutImage strips.
mod events;
mod surface;
mod window;
use super::Result;
use crate::{runtime::Runtime, ui};
use events::keyboard;
use kbvm::lookup::LookupTable;
use std::os::fd::AsRawFd;
use surface::{Surface, Target};
use window::XWindow;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::{Event, shm, xproto::*};
use x11rb::rust_connection::RustConnection;

struct Session<'a> {
    target: Target<'a>,
    window: XWindow,
    keys: LookupTable,
    surface: Surface,
    dimensions: (u32, u32),
    can_share: bool,
    pending: Option<Event>,
    busy: Option<u32>,
}

fn initial_size(conn: &RustConnection, screen: &Screen, app: &ui::App) -> Result<(u16, u16)> {
    let depth = screen.root_depth;
    if !(depth == 24 || depth == 32)
        || !conn
            .setup()
            .pixmap_formats
            .iter()
            .any(|f| f.depth == depth && f.bits_per_pixel == 32)
    {
        return Err("Для X11 требуется TrueColor 24/32".into());
    }
    let w = screen
        .width_in_pixels
        .saturating_sub(60)
        .clamp(360, app.initial_size().0 as u16);
    let h = screen.height_in_pixels.saturating_sub(86).clamp(
        if app.is_mini() { 68 } else { 240 },
        app.initial_size().1 as u16,
    );

    Ok((w, h))
}
pub(super) fn run(mut rt: Runtime, portable: bool) -> Result<()> {
    let (conn, index) = RustConnection::connect(None)?;
    let screen = &conn.setup().roots[index];

    let (w, h) = initial_size(&conn, screen, &rt.app)?;
    rt.resize(w as u32, h as u32, 1.);
    let keys = keyboard(&conn)?;
    super::desktop::register(portable, true);
    let window = XWindow::new(&conn, screen, w, h, &rt.app)?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, window.id, &CreateGCAux::new().graphics_exposures(0))?;
    let can_share = conn
        .extension_information(shm::X11_EXTENSION_NAME)?
        .is_some()
        && shm::query_version(&conn)?
            .reply()
            .is_ok_and(|v| (v.major_version, v.minor_version) >= (1, 2));
    let surface = Surface::new(&conn, rt.width, rt.height, can_share)?;

    let mut session = Session {
        target: Target {
            conn: &conn,
            win: window.id,
            gc,
            depth: screen.root_depth,
        },
        window,
        keys,
        surface,
        dimensions: (rt.width, rt.height),
        can_share,
        pending: None,
        busy: None,
    };
    session.run(&mut rt)?;
    rt.app.save();
    Ok(())
}

impl Session<'_> {
    fn run(&mut self, rt: &mut Runtime) -> Result<()> {
        while self.events(rt)? {
            rt.tick()?;
            let draw = self.busy.is_none() && rt.should_draw();
            if draw {
                self.paint(rt)?;
            }
            let conn = self.target.conn;
            conn.flush()?;
            // Process the SHM fence in events() before reusing this buffer.
            // If it arrives late, the next pass waits on the display fd.
            if draw && self.busy.is_some() && rt.wait_for_frame()? {
                continue;
            }
            self.pending = conn.poll_for_event()?;
            if self.pending.is_none() {
                let animation = if self.busy.is_none() {
                    rt.motion_deadline()
                } else {
                    None
                };
                rt.wait(conn.stream().as_raw_fd(), animation, false, None)?;
            }
        }
        Ok(())
    }

    fn events(&mut self, rt: &mut Runtime) -> Result<bool> {
        let conn = self.target.conn;
        for _ in 0..192 {
            let Some(event) = (if self.pending.is_some() {
                self.pending.take()
            } else {
                conn.poll_for_event()?
            }) else {
                break;
            };
            if let Event::ShmCompletion(done) = event {
                if self.busy == Some(done.shmseg) {
                    self.busy = None
                }
                continue;
            }
            if let Event::Error(ref e) = event
                && self.busy.is_some()
            {
                return Err(format!("Ошибка вывода X11: {e:?}").into());
            }
            if !self.window.handle(conn, rt, &mut self.keys, event)? {
                return Ok(false);
            }
        }

        Ok(true)
    }

    fn paint(&mut self, rt: &mut Runtime) -> Result<()> {
        let conn = self.target.conn;
        if self.dimensions != (rt.width, rt.height) {
            if let Surface::Shared(_, id) = &self.surface {
                shm::detach(conn, *id)?;
            }
            self.surface = Surface::new(conn, rt.width, rt.height, self.can_share)?;
            self.dimensions = (rt.width, rt.height);
        }
        self.busy = self.surface.paint(rt, &self.target)?;
        Ok(())
    }
}

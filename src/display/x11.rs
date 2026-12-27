//! X11 wire protocol over a RustConnection. For local displays, share the
//! framebuffer via MIT-SHM. For remote displays, send bounded PutImage strips.
use super::{Mapping, Result, buffer_len, lookup};
use crate::runtime::Runtime;
use crate::ui::{self, Mods, WindowCmd};
use kbvm::{Keycode, lookup::LookupTable, xkb::x11::KbvmX11Ext};
use std::os::fd::AsRawFd;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::{Event, shm, xproto::*};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        WM_PROTOCOLS, WM_DELETE_WINDOW, WM_CHANGE_STATE, _NET_WM_NAME,
        UTF8_STRING, _MOTIF_WM_HINTS, _NET_WM_PID, _NET_WM_ICON,
        _NET_WM_MOVERESIZE, _NET_WM_STATE, _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_MAXIMIZED_HORZ, CLIPBOARD, TARGETS, TASKER_PASTE,
    }
}

enum Surface {
    Shared(Mapping, u32),
    Local(Vec<u8>),
}
impl Surface {
    fn new(conn: &RustConnection, w: u32, h: u32, can_share: bool) -> Result<Self> {
        if can_share && let Ok(mapping) = Mapping::new(w, h) {
            let id = conn.generate_id()?;
            if shm::attach_fd(conn, id, mapping.fd.try_clone()?, true)?
                .check()
                .is_ok()
            {
                return Ok(Self::Shared(mapping, id));
            }
        }
        Ok(Self::Local(vec![0; buffer_len(w, h)?]))
    }
    fn paint(
        &mut self,
        rt: &mut Runtime,
        conn: &RustConnection,
        win: Window,
        gc: Gcontext,
        depth: u8,
    ) -> Result<Option<u32>> {
        let w = rt.width as u16;
        let h = rt.height as u16;
        let buf = match self {
            Self::Shared(map, _) => map.bytes(),
            Self::Local(buf) => buf.as_mut_slice(),
        };
        let updates = if rt.app.dirty {
            rt.paint(buf);
            vec![(0u16, 0u16, w, h)]
        } else {
            rt.app
                .animate(buf, rt.width, 0)
                .into_iter()
                .map(|r| (r.x as u16, r.y as u16, r.w as u16, r.h as u16))
                .collect()
        };
        let count = updates.len();
        match self {
            Self::Shared(_, id) => {
                // A completion event for the final request fences all previous
                // reads. Don't block the UI for a GetInputFocus round trip.
                for (i, (x, y, width, height)) in updates.into_iter().enumerate() {
                    shm::put_image(
                        conn,
                        win,
                        gc,
                        w,
                        h,
                        x,
                        y,
                        width,
                        height,
                        x as i16,
                        y as i16,
                        depth,
                        ImageFormat::Z_PIXMAP.into(),
                        i + 1 == count,
                        *id,
                        0,
                    )?;
                }
                Ok((count > 0).then_some(*id))
            }
            Self::Local(buf) => {
                let mut scratch = Vec::new();
                let stride = usize::from(w) * 4;
                for (x, y, width, height) in updates {
                    let bytes = width as usize * 4;
                    let rows = ((conn.maximum_request_bytes() - 64) / bytes).max(1);
                    let src = &buf[(y as usize) * stride..][..height as usize * stride];
                    for (n, chunk) in src.chunks(rows * stride).enumerate() {
                        let data = if width == w {
                            chunk
                        } else {
                            scratch.clear();
                            for row in chunk.chunks_exact(stride) {
                                scratch.extend_from_slice(&row[x as usize * 4..][..bytes]);
                            }
                            &scratch
                        };
                        conn.put_image(
                            ImageFormat::Z_PIXMAP,
                            win,
                            gc,
                            width,
                            (data.len() / bytes) as u16,
                            x as i16,
                            (y as usize + n * rows) as i16,
                            0,
                            depth,
                            data,
                        )?;
                    }
                }
                Ok(None)
            }
        }
    }
}

struct XWindow {
    id: Window,
    root: Window,
    atoms: Atoms,
    clip: String,
    cursors: Vec<(ui::Cursor, u32)>,
    cursor: ui::Cursor,
    root_xy: (i16, i16),
}

fn keyboard(conn: &RustConnection) -> Result<LookupTable> {
    conn.setup_xkb_extension()?;
    let id = conn.get_xkb_core_device_id()?;
    Ok(conn.get_xkb_keymap(id)?.to_builder().build_lookup_table())
}

impl XWindow {
    fn new(conn: &RustConnection, screen: &Screen, w: u16, h: u16) -> Result<Self> {
        let id = conn.generate_id()?;
        let root = screen.root;
        let a = Atoms::new(conn)?.reply()?;
        let flags = EventMask::EXPOSURE
            | EventMask::VISIBILITY_CHANGE
            | EventMask::STRUCTURE_NOTIFY
            | EventMask::KEY_PRESS
            | EventMask::POINTER_MOTION
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::LEAVE_WINDOW
            | EventMask::ENTER_WINDOW
            | EventMask::PROPERTY_CHANGE
            | EventMask::FOCUS_CHANGE;
        let attrs = CreateWindowAux::new()
            .event_mask(flags)
            .background_pixel(0x11151d);
        conn.create_window(
            screen.root_depth,
            id,
            root,
            (screen.width_in_pixels.saturating_sub(w) / 2) as i16,
            (screen.height_in_pixels.saturating_sub(h) / 2) as i16,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &attrs,
        )?
        .check()?;
        conn.change_property8(
            PropMode::REPLACE,
            id,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Tasker",
        )?;
        conn.change_property8(
            PropMode::REPLACE,
            id,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"tasker\0Tasker\0",
        )?;
        conn.change_property8(
            PropMode::REPLACE,
            id,
            a._NET_WM_NAME,
            a.UTF8_STRING,
            "Tasker — Диспетчер задач".as_bytes(),
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            id,
            a.WM_PROTOCOLS,
            AtomEnum::ATOM,
            &[a.WM_DELETE_WINDOW],
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            id,
            a._NET_WM_PID,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            id,
            a._MOTIF_WM_HINTS,
            a._MOTIF_WM_HINTS,
            &[2, 0, 0, 0, 0],
        )?;
        let mut hints = [0; 18];
        hints[0] = 16;
        hints[5] = ui::MIN_WIDTH as u32;
        hints[6] = ui::MIN_HEIGHT as u32;
        conn.change_property32(
            PropMode::REPLACE,
            id,
            AtomEnum::WM_NORMAL_HINTS,
            AtomEnum::WM_SIZE_HINTS,
            &hints,
        )?;
        let icon = ui::icon_pixels();
        conn.change_property32(
            PropMode::REPLACE,
            id,
            a._NET_WM_ICON,
            AtomEnum::CARDINAL,
            &icon,
        )?;
        let mut cursors = Vec::new();
        let cursor_font = conn.generate_id()?;
        if conn.open_font(cursor_font, b"cursor")?.check().is_ok() {
            for (cursor, idx) in [(ui::Cursor::Hand, 60), (ui::Cursor::Text, 152)]
                .into_iter()
                .chain(
                    [134, 138, 136, 96, 14, 16, 12, 70]
                        .into_iter()
                        .enumerate()
                        .map(|(i, k)| (ui::Cursor::Resize(i as u8), k)),
                )
            {
                let cur = conn.generate_id()?;
                if conn
                    .create_glyph_cursor(
                        cur,
                        cursor_font,
                        cursor_font,
                        idx,
                        idx + 1,
                        0,
                        0,
                        0,
                        65535,
                        65535,
                        65535,
                    )?
                    .check()
                    .is_ok()
                {
                    cursors.push((cursor, cur));
                }
            }
            conn.close_font(cursor_font)?;
        }
        conn.map_window(id)?;
        Ok(Self {
            id,
            root,
            atoms: a,
            clip: String::new(),
            cursors,
            cursor: ui::Cursor::Default,
            root_xy: (0, 0),
        })
    }
    fn message(&self, conn: &RustConnection, atom: u32, data: [u32; 5]) -> Result<()> {
        let event = ClientMessageEvent::new(32, self.id, atom, data);
        conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
            event,
        )?;
        Ok(())
    }
    fn outputs(&mut self, conn: &RustConnection, rt: &mut Runtime) -> Result<bool> {
        let a = &self.atoms;
        for cmd in rt.app.out.drain(..) {
            match cmd {
                WindowCmd::Close => return Ok(false),
                WindowCmd::Move | WindowCmd::Resize(_) => {
                    let direction = if let WindowCmd::Resize(edge) = cmd {
                        edge as u32
                    } else {
                        8
                    };
                    conn.ungrab_pointer(CURRENT_TIME)?;
                    self.message(
                        conn,
                        a._NET_WM_MOVERESIZE,
                        [
                            self.root_xy.0 as u32,
                            self.root_xy.1 as u32,
                            direction,
                            1,
                            1,
                        ],
                    )?;
                }
                WindowCmd::Minimize => self.message(conn, a.WM_CHANGE_STATE, [3, 0, 0, 0, 0])?,
                WindowCmd::Maximize => self.message(
                    conn,
                    a._NET_WM_STATE,
                    [
                        2,
                        a._NET_WM_STATE_MAXIMIZED_VERT,
                        a._NET_WM_STATE_MAXIMIZED_HORZ,
                        1,
                        0,
                    ],
                )?,
                WindowCmd::Copy(text) => {
                    self.clip = text;
                    conn.set_selection_owner(self.id, a.CLIPBOARD, CURRENT_TIME)?;
                }
                WindowCmd::Paste => {
                    conn.convert_selection(
                        self.id,
                        a.CLIPBOARD,
                        a.UTF8_STRING,
                        a.TASKER_PASTE,
                        CURRENT_TIME,
                    )?;
                }
            }
        }
        let cursor = rt.app.cursor();
        if cursor != self.cursor {
            let id = self
                .cursors
                .iter()
                .find(|(kind, _)| *kind == cursor)
                .map_or(0, |(_, cur)| *cur);
            conn.change_window_attributes(self.id, &ChangeWindowAttributesAux::new().cursor(id))?;
            self.cursor = cursor;
        }
        Ok(true)
    }
    fn provide(&self, conn: &RustConnection, e: SelectionRequestEvent) -> Result<()> {
        let a = &self.atoms;
        let mut property = if e.property == NONE {
            e.target
        } else {
            e.property
        };
        if e.target == a.TARGETS {
            conn.change_property32(
                PropMode::REPLACE,
                e.requestor,
                property,
                AtomEnum::ATOM,
                &[a.TARGETS, a.UTF8_STRING, AtomEnum::STRING.into()],
            )?;
        } else if e.target == a.UTF8_STRING || e.target == AtomEnum::STRING.into() {
            for (idx, chunk) in self
                .clip
                .as_bytes()
                .chunks(conn.maximum_request_bytes().saturating_sub(64).max(1))
                .enumerate()
            {
                let mode = if idx == 0 {
                    PropMode::REPLACE
                } else {
                    PropMode::APPEND
                };
                conn.change_property8(mode, e.requestor, property, e.target, chunk)?;
            }
        } else {
            property = NONE;
        }
        conn.send_event(
            false,
            e.requestor,
            EventMask::NO_EVENT,
            SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: e.time,
                requestor: e.requestor,
                selection: e.selection,
                target: e.target,
                property,
            },
        )?;
        Ok(())
    }

    fn handle(
        &mut self,
        conn: &RustConnection,
        rt: &mut Runtime,
        keys: &mut LookupTable,
        event: Event,
    ) -> Result<bool> {
        let a = &self.atoms;
        match event {
            Event::ClientMessage(e)
                if e.type_ == a.WM_PROTOCOLS && e.data.as_data32()[0] == a.WM_DELETE_WINDOW =>
            {
                return Ok(false);
            }
            Event::DestroyNotify(_) => return Ok(false),
            Event::Expose(_) => rt.app.dirty = true,
            // Some X servers also notify when another window hides the
            // entire plot. Keep sampling history, but stop the frame timer.
            Event::VisibilityNotify(e) => rt.set_visible(e.state != Visibility::FULLY_OBSCURED),
            Event::UnmapNotify(_) => rt.set_visible(false),
            Event::MapNotify(_) => {
                rt.set_visible(true);
                rt.app.dirty = true;
            }
            Event::ConfigureNotify(e) => {
                rt.resize(e.width.max(1) as u32, e.height.max(1) as u32, 1.)
            }
            Event::MotionNotify(e) => rt.pointer(e.event_x.into(), e.event_y.into()),
            Event::EnterNotify(e) => rt.pointer(e.event_x.into(), e.event_y.into()),
            Event::LeaveNotify(_) => rt.app.leave(),
            Event::FocusOut(_) => rt.app.lost_focus(),
            Event::ButtonPress(e) => {
                rt.pointer(e.event_x.into(), e.event_y.into());
                self.root_xy = (e.root_x, e.root_y);
                match e.detail {
                    4 => rt.app.wheel(-1),
                    5 => rt.app.wheel(1),
                    n => rt
                        .app
                        .press(n as u32, Mods::from_mask(u16::from(e.state) as u32)),
                }
            }
            Event::ButtonRelease(_) => rt.app.release(),
            Event::KeyPress(e) => {
                let state = u16::from(e.state) as u32;
                if let Some(key) = lookup(
                    keys,
                    Keycode::from_x11(e.detail.into()),
                    state >> 13 & 3,
                    state & 0xff,
                ) {
                    rt.app.key(key);
                }
            }
            Event::MappingNotify(_) | Event::XkbMapNotify(_) | Event::XkbNewKeyboardNotify(_) => {
                if let Ok(updated) = keyboard(conn) {
                    *keys = updated;
                }
            }
            Event::PropertyNotify(e) if e.atom == a._NET_WM_STATE => {
                let reply = conn
                    .get_property(false, self.id, a._NET_WM_STATE, AtomEnum::ATOM, 0, 64)?
                    .reply()?;
                rt.app.maximized = reply.value32().is_some_and(|mut states| {
                    states.any(|state| state == a._NET_WM_STATE_MAXIMIZED_VERT)
                });
                rt.app.dirty = true;
            }
            Event::SelectionClear(_) => self.clip.clear(),
            Event::SelectionRequest(e) if e.selection == a.CLIPBOARD => self.provide(conn, e)?,
            Event::SelectionNotify(e) if e.selection == a.CLIPBOARD => {
                if e.property == a.TASKER_PASTE {
                    let reply = conn
                        .get_property(true, self.id, a.TASKER_PASTE, a.UTF8_STRING, 0, 4096)?
                        .reply()?;
                    rt.app.paste(&String::from_utf8_lossy(&reply.value));
                } else {
                    rt.app.clipboard_failed();
                }
            }
            _ => {}
        }
        self.outputs(conn, rt)
    }
}

pub(super) fn run(mut rt: Runtime, portable: bool) -> Result<()> {
    let (conn, index) = RustConnection::connect(None)?;
    let screen = &conn.setup().roots[index];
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
        .clamp(360, ui::START_WIDTH as u16);
    let h = screen
        .height_in_pixels
        .saturating_sub(86)
        .clamp(240, ui::START_HEIGHT as u16);
    rt.resize(w as u32, h as u32, 1.);
    let mut keys = keyboard(&conn)?;
    super::desktop::register(portable, true);
    let mut window = XWindow::new(&conn, screen, w, h)?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, window.id, &CreateGCAux::new().graphics_exposures(0))?;
    let can_share = conn
        .extension_information(shm::X11_EXTENSION_NAME)?
        .is_some()
        && shm::query_version(&conn)?
            .reply()
            .is_ok_and(|v| (v.major_version, v.minor_version) >= (1, 2));
    let mut surface = Surface::new(&conn, rt.width, rt.height, can_share)?;
    let mut dimensions = (rt.width, rt.height);
    let mut pending = None;
    let mut busy = None;
    loop {
        for _ in 0..192 {
            let Some(event) = (if pending.is_some() {
                pending.take()
            } else {
                conn.poll_for_event()?
            }) else {
                break;
            };
            if let Event::ShmCompletion(done) = event {
                if busy == Some(done.shmseg) {
                    busy = None
                }
                continue;
            }
            if let Event::Error(ref e) = event
                && busy.is_some()
            {
                return Err(format!("Ошибка вывода X11: {e:?}").into());
            }
            if !window.handle(&conn, &mut rt, &mut keys, event)? {
                return Ok(());
            }
        }
        rt.tick()?;
        if busy.is_none() && rt.should_draw() {
            if dimensions != (rt.width, rt.height) {
                if let Surface::Shared(_, id) = &surface {
                    shm::detach(&conn, *id)?;
                }
                surface = Surface::new(&conn, rt.width, rt.height, can_share)?;
                dimensions = (rt.width, rt.height);
            }
            busy = surface.paint(&mut rt, &conn, window.id, gc, depth)?;
        }
        conn.flush()?;
        pending = conn.poll_for_event()?;
        if pending.is_none() {
            let animation = if busy.is_none() {
                rt.motion_deadline()
            } else {
                None
            };
            rt.wait(conn.stream().as_raw_fd(), animation, false, None)?;
        }
    }
}

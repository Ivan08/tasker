use super::window::XWindow;
use crate::{
    display::{Result, shared::lookup},
    runtime::Runtime,
    ui::{self, Mods, WindowCmd},
};
use kbvm::{Keycode, lookup::LookupTable, xkb::x11::KbvmX11Ext};
use x11rb::connection::RequestConnection;
use x11rb::protocol::{Event, xproto::*};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};
pub(super) fn keyboard(conn: &RustConnection) -> Result<LookupTable> {
    conn.setup_xkb_extension()?;
    let id = conn.get_xkb_core_device_id()?;
    Ok(conn.get_xkb_keymap(id)?.to_builder().build_lookup_table())
}

impl XWindow {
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

                WindowCmd::Move => self.start_move(conn, 8)?,
                WindowCmd::Resize(edge) => self.start_move(conn, edge as u32)?,
                WindowCmd::Minimize => self.message(conn, a.WM_CHANGE_STATE, [3, 0, 0, 0, 0])?,

                WindowCmd::Maximize => self.maximize(conn)?,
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

        self.update_cursor(conn, rt.app.cursor())?;
        Ok(true)
    }

    fn start_move(&self, conn: &RustConnection, direction: u32) -> Result<()> {
        let a = &self.atoms;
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

        Ok(())
    }
    fn maximize(&self, conn: &RustConnection) -> Result<()> {
        let a = &self.atoms;
        self.message(
            conn,
            a._NET_WM_STATE,
            [
                2,
                a._NET_WM_STATE_MAXIMIZED_VERT,
                a._NET_WM_STATE_MAXIMIZED_HORZ,
                1,
                0,
            ],
        )
    }
    fn update_cursor(&mut self, conn: &RustConnection, cursor: ui::Cursor) -> Result<()> {
        if cursor != self.cursor {
            let id = self
                .cursors
                .iter()
                .find(|(kind, _)| *kind == cursor)
                .map_or(0, |(_, cur)| *cur);
            conn.change_window_attributes(self.id, &ChangeWindowAttributesAux::new().cursor(id))?;
            self.cursor = cursor;
        }

        Ok(())
    }

    fn send_text(
        &self,
        conn: &RustConnection,
        e: &SelectionRequestEvent,
        property: Atom,
    ) -> Result<()> {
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

        Ok(())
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
            self.send_text(conn, &e, property)?;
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

    pub fn handle(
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

            other => self.input(conn, rt, keys, other)?,
        }
        self.outputs(conn, rt)
    }

    fn input(
        &mut self,
        conn: &RustConnection,
        rt: &mut Runtime,
        keys: &mut LookupTable,
        event: Event,
    ) -> Result<()> {
        match event {
            Event::MotionNotify(e) => rt.pointer(e.event_x.into(), e.event_y.into()),
            Event::EnterNotify(e) => rt.pointer(e.event_x.into(), e.event_y.into()),
            Event::LeaveNotify(_) => rt.app.leave(),
            Event::FocusOut(_) => rt.app.lost_focus(),

            Event::ButtonPress(e) => self.press(rt, e),
            Event::ButtonRelease(_) => rt.app.release(),
            Event::KeyPress(e) => key_press(rt, keys, e),
            other => self.property(conn, rt, keys, other)?,
        }
        Ok(())
    }
    fn press(&mut self, rt: &mut Runtime, e: ButtonPressEvent) {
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

    fn property(
        &mut self,
        conn: &RustConnection,
        rt: &mut Runtime,
        keys: &mut LookupTable,
        event: Event,
    ) -> Result<()> {
        let a = &self.atoms;
        match event {
            Event::MappingNotify(_) | Event::XkbMapNotify(_) | Event::XkbNewKeyboardNotify(_) => {
                if let Ok(updated) = keyboard(conn) {
                    *keys = updated;
                }
            }
            Event::PropertyNotify(e) if e.atom == a._NET_WM_STATE => {
                self.window_state(conn, rt)?;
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

        Ok(())
    }

    fn window_state(&self, conn: &RustConnection, rt: &mut Runtime) -> Result<()> {
        let a = &self.atoms;
        let reply = conn
            .get_property(false, self.id, a._NET_WM_STATE, AtomEnum::ATOM, 0, 64)?
            .reply()?;
        rt.app.maximized = reply
            .value32()
            .is_some_and(|mut states| states.any(|state| state == a._NET_WM_STATE_MAXIMIZED_VERT));
        rt.app.dirty = true;

        Ok(())
    }
}

fn key_press(rt: &mut Runtime, keys: &LookupTable, e: KeyPressEvent) {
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

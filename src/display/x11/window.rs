use crate::{display::Result, ui};
use x11rb::{
    connection::Connection, protocol::xproto::*, rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};
x11rb::atom_manager! {
    pub(super) Atoms: AtomsCookie {
        WM_PROTOCOLS, WM_DELETE_WINDOW, WM_CHANGE_STATE, _NET_WM_STATE_ABOVE, _NET_WM_NAME,
        UTF8_STRING, _MOTIF_WM_HINTS, _NET_WM_PID, _NET_WM_ICON,
        _NET_WM_MOVERESIZE, _NET_WM_STATE, _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_MAXIMIZED_HORZ, CLIPBOARD, TARGETS, TASKER_PASTE,
    }
}

pub(super) struct XWindow {
    pub id: Window,
    pub root: Window,
    pub atoms: Atoms,
    pub clip: String,
    pub cursors: Vec<(ui::Cursor, u32)>,
    pub cursor: ui::Cursor,
    pub root_xy: (i16, i16),
}

impl XWindow {
    pub fn new(
        conn: &RustConnection,
        screen: &Screen,
        w: u16,
        h: u16,
        app: &ui::App,
    ) -> Result<Self> {
        let id = conn.generate_id()?;
        let root = screen.root;
        let a = Atoms::new(conn)?.reply()?;
        create(conn, screen, id, (w, h))?;
        identity(conn, id, &a)?;
        hints(conn, id, &a, app.minimum())?;
        if app.is_mini() {
            conn.change_property32(
                PropMode::REPLACE,
                id,
                a._NET_WM_STATE,
                AtomEnum::ATOM,
                &[a._NET_WM_STATE_ABOVE],
            )?;
        }
        let cursors = cursors(conn)?;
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
}

fn create(conn: &RustConnection, screen: &Screen, id: Window, (w, h): (u16, u16)) -> Result<()> {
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
        screen.root,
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

    Ok(())
}
fn identity(conn: &RustConnection, id: Window, a: &Atoms) -> Result<()> {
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
        format!("Tasker — {}", tasker::lang::tr("Диспетчер задач")).as_bytes(),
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

    Ok(())
}
fn hints(conn: &RustConnection, id: Window, a: &Atoms, min: (i32, i32)) -> Result<()> {
    conn.change_property32(
        PropMode::REPLACE,
        id,
        a._MOTIF_WM_HINTS,
        a._MOTIF_WM_HINTS,
        &[2, 0, 0, 0, 0],
    )?;
    let mut hints = [0; 18];
    hints[0] = 16;
    hints[5] = min.0 as u32;
    hints[6] = min.1 as u32;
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

    Ok(())
}
fn cursors(conn: &RustConnection) -> Result<Vec<(ui::Cursor, u32)>> {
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

    Ok(cursors)
}

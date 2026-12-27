use crate::display::{
    Result,
    shared::{Mapping, buffer_len},
};
use crate::runtime::Runtime;
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{shm, xproto::*},
    rust_connection::RustConnection,
};

type Damage = (u16, u16, u16, u16);
pub(super) struct Target<'a> {
    pub conn: &'a RustConnection,
    pub win: Window,
    pub gc: Gcontext,
    pub depth: u8,
}

pub(super) enum Surface {
    Shared(Mapping, u32),
    Local(Vec<u8>),
}
impl Surface {
    pub fn new(conn: &RustConnection, w: u32, h: u32, can_share: bool) -> Result<Self> {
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

    pub fn paint(&mut self, rt: &mut Runtime, target: &Target<'_>) -> Result<Option<u32>> {
        let w = rt.width as u16;
        let h = rt.height as u16;
        let buf = match self {
            Self::Shared(map, _) => map.bytes(),
            Self::Local(buf) => buf.as_mut_slice(),
        };
        let updates = if rt.app.needs_paint() {
            rt.paint(buf);
            vec![(0u16, 0u16, w, h)]
        } else {
            rt.app
                .animate(buf, rt.width, 0)
                .into_iter()
                .map(|r| (r.x as u16, r.y as u16, r.w as u16, r.h as u16))
                .collect()
        };

        match self {
            Self::Shared(_, id) => target.shared(*id, (w, h), updates),
            Self::Local(buf) => {
                target.local(buf, w, updates)?;
                Ok(None)
            }
        }
    }
}

impl Target<'_> {
    fn shared(&self, id: u32, (w, h): (u16, u16), updates: Vec<Damage>) -> Result<Option<u32>> {
        let Self {
            conn,
            win,
            gc,
            depth,
        } = *self;
        let count = updates.len();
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
                id,
                0,
            )?;
        }
        Ok((count > 0).then_some(id))
    }

    fn local(&self, buf: &[u8], w: u16, updates: Vec<Damage>) -> Result<()> {
        let Self {
            conn,
            win,
            gc,
            depth,
        } = *self;
        let mut scratch = Vec::new();
        let stride = usize::from(w) * 4;
        for (x, y, width, height) in updates {
            let bytes = width as usize * 4;
            let rows = ((conn.maximum_request_bytes().saturating_sub(64)) / bytes).max(1);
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

        Ok(())
    }
}

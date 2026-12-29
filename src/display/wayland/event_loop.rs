use super::*;

pub(in crate::display) fn run(rt: Runtime, conn: Connection, portable: bool) -> Result<()> {
    let (registry, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();

    let shell = Shell::bind(&registry, &qh, portable)?;
    let (w, h) = rt.app.minimum();
    shell.top.set_min_size(w, h);
    let clipboard = Clipboard::bind(&registry, &qh, shell.seat.as_ref());
    shell.surface.commit();
    let mut state = State::new(rt, shell, clipboard);
    while state.running {
        queue.dispatch_pending(&mut state)?;
        if !state.running {
            break;
        }
        state.update(&qh)?;
        let write = flush(&queue)?;
        if !state.running {
            break;
        }
        let Some(guard) = queue.prepare_read() else {
            continue;
        };

        if state.wait(&conn, write)? {
            match guard.read() {
                Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
                Ok(_) => {}
            }
        }
    }
    state.rt.app.save();
    Ok(())
}

impl State {
    fn update(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        self.repeat_key();
        self.read_paste();
        self.rt.tick()?;
        self.outputs(qh)?;
        self.present(qh)
    }

    fn wait(&self, conn: &Connection, write: bool) -> Result<bool> {
        let paste = self.clipboard.incoming.as_ref();
        if !write
            && self.configured
            && self.repeat.is_none()
            && paste.is_none()
            && self.buffers.iter().any(|b| b.held)
            && self.rt.wait_for_frame()?
        {
            // Single reader. Drain releases and input before trying to
            // acquire the next slot. A late release just yields WouldBlock.
            return Ok(true);
        }
        let animation = if self.configured
            && (self.buffers.len() < 2 || self.buffers.iter().any(|b| !b.held))
        {
            self.rt.motion_deadline()
        } else {
            None
        };
        let deadline = self
            .repeat
            .map(|(_, t)| t)
            .into_iter()
            .chain(paste.map(|(_, t, _)| *t))
            .chain(animation)
            .min();
        let ready = self.rt.wait(
            conn.as_fd().as_raw_fd(),
            deadline,
            write,
            paste.map(|(fd, _, _)| fd.as_raw_fd()),
        )?;

        Ok(ready & libc::POLLIN != 0)
    }
}

fn flush(queue: &wayland_client::EventQueue<State>) -> Result<bool> {
    match queue.flush() {
        Ok(()) => Ok(false),
        Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => Ok(true),
        Err(e) => Err(e.into()),
    }
}

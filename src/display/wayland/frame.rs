use super::*;

impl Buffer {
    pub(super) fn new(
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

impl State {
    pub(super) fn present(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        if !self.configured || !self.rt.should_draw() {
            return Ok(());
        }
        let size = (
            (self.width as f32 * self.scale).round().max(1.) as u32,
            (self.height as f32 * self.scale).round().max(1.) as u32,
        );
        self.rt.resize(size.0, size.1, self.scale);

        let Some(index) = self.acquire(size, qh)? else {
            return Ok(());
        };
        let mut damage = vec![];
        self.rt.app.dirty |= !self.buffers.iter().any(|b| b.current);
        if self.rt.app.needs_paint() {
            self.full_frame(index);
        } else {
            self.seed(index);
            damage = self
                .rt
                .app
                .animate(self.buffers[index].map.bytes(), size.0, index);
            if damage.is_empty() {
                return Ok(());
            }
        }
        self.attach(index);
        if damage.is_empty() || self.shell.surface.version() < 4 {
            self.shell.surface.damage(0, 0, self.width, self.height);
        } else {
            for r in damage {
                self.shell.surface.damage_buffer(r.x, r.y, r.w, r.h);
            }
        }
        self.shell.surface.commit();
        Ok(())
    }

    fn full_frame(&mut self, index: usize) {
        if !self.rt.app.dirty {
            self.seed(index);
        }
        for b in &mut self.buffers {
            b.current = false;
        }
        self.rt.paint(self.buffers[index].map.bytes());
        // The viewport and scale persist across commits. A resize always
        // causes a full paint, so scrolling never has to resubmit them.
        if let Some(viewport) = &self.shell.viewport {
            viewport.set_destination(self.width, self.height);
        } else {
            self.shell.surface.set_buffer_scale(self.scale as i32);
        }
    }

    fn attach(&mut self, index: usize) {
        let target = &mut self.buffers[index];
        target.current = true;
        target.held = true;
        self.shell.surface.attach(Some(&target.object), 0, 0);
    }

    fn acquire(&mut self, size: (u32, u32), qh: &QueueHandle<Self>) -> Result<Option<usize>> {
        // Keep at most two frames. A compositor may keep the front buffer
        // until its replacement arrives, even for an idle window.
        self.buffers.retain(|b| b.size == size);
        let index = if let Some(i) = self.buffers.iter().position(|b| !b.held) {
            i
        } else if self.buffers.len() < 2 {
            self.buffers
                .push(Buffer::new(&self.shell.shm, size, qh, false)?);
            self.buffers.len() - 1
        } else {
            return Ok(None);
        };

        Ok(Some(index))
    }

    fn seed(&mut self, index: usize) {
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
    }
}

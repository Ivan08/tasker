use super::*;

use wayland_client::globals::GlobalList;
impl Clipboard {
    pub(super) fn bind(
        registry: &GlobalList,
        qh: &QueueHandle<State>,
        seat: Option<&wl_seat::WlSeat>,
    ) -> Self {
        let manager: Option<wl_data_device_manager::WlDataDeviceManager> =
            registry.bind(qh, 1..=3, ()).ok();
        let device = manager
            .as_ref()
            .zip(seat)
            .map(|(m, s)| m.get_data_device(s, qh, ()));

        Self {
            manager,
            device,
            ..Default::default()
        }
    }

    pub(super) fn selection(&mut self, event: wl_data_device::Event) {
        match event {
            wl_data_device::Event::Selection { id } => {
                if let Some(old) = self.offer.take()
                    && Some(&old) != id.as_ref()
                {
                    self.offers.remove(&old);
                    old.destroy();
                }
                self.offer = id;
            }
            wl_data_device::Event::Enter {
                id: Some(offer), ..
            } => {
                self.offers.remove(&offer);
                offer.destroy();
            }
            _ => {}
        }
    }

    pub(super) fn offer(
        &mut self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && mime_type.to_ascii_lowercase().starts_with("text/plain")
        {
            self.offers.insert(offer.clone(), mime_type);
        }
    }

    pub(super) fn send(
        &mut self,
        source: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
    ) {
        if self.source.as_ref() != Some(source) {
            return;
        }
        match event {
            wl_data_source::Event::Send { fd, .. } => {
                let value = self.value.clone();
                // A slow paste client must not hold up the main event loop.
                let _ = std::thread::Builder::new()
                    .name("tasker-clipboard".into())
                    .spawn(move || {
                        let mut file = File::from(fd);
                        let _ = file.write_all(value.as_bytes());
                    });
            }
            wl_data_source::Event::Cancelled => {
                self.source = None;
                self.value = "".into();
                source.destroy();
            }
            _ => {}
        }
    }
}

impl State {
    pub(super) fn copy(&mut self, text: String, qh: &QueueHandle<Self>) {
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
    pub(super) fn paste(&mut self) -> Result<()> {
        let clip = &mut self.clipboard;
        if let Some(offer) = &clip.offer
            && let Some(mime) = clip.offers.get(offer)
        {
            let (rx, tx) = UnixStream::pair()?;
            rx.set_nonblocking(true)?;
            offer.receive(mime.clone(), tx.as_fd());
            clip.incoming = Some((rx, Instant::now() + Duration::from_secs(2), Vec::new()));
        } else {
            self.rt.app.clipboard_failed();
        }

        Ok(())
    }
    pub(super) fn read_paste(&mut self) {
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
}

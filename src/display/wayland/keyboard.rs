use super::*;

impl State {
    fn key(&mut self, code: u32) -> bool {
        if let Some(keys) = &self.keys
            && let Some(key) = lookup(keys, Keycode::from_evdev(code), self.group, self.mask)
        {
            let repeat = !key.mods.ctrl
                && !key.mods.alt
                && (matches!(code, 14 | 103 | 105 | 106 | 108 | 104 | 109)
                    || key.ch.is_some_and(|c| !c.is_control() && c != ' '));
            self.rt.app.key(key);
            repeat
        } else {
            false
        }
    }
    pub(super) fn repeat_key(&mut self) {
        if let Some((code, t)) = self.repeat
            && Instant::now() >= t
        {
            self.repeat = if self.key(code) && self.repeat_rate > 0 {
                Some((
                    code,
                    Instant::now() + Duration::from_millis(1000 / self.repeat_rate as u64),
                ))
            } else {
                None
            };
        }
    }

    pub(super) fn keyboard_event(&mut self, event: wl_keyboard::Event) {
        use wl_keyboard::Event;
        match event {
            Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => self.keymap(File::from(fd), size),
            Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                self.group = group;
                self.mask = mods_depressed | mods_latched | mods_locked;
            }
            Event::RepeatInfo { rate, delay } => {
                self.repeat_rate = rate.clamp(0, 100);
                self.repeat_delay = delay.clamp(100, 3000);
            }
            Event::Key {
                key,
                state: WEnum::Value(state),
                serial,
                ..
            } => self.keystroke(key, state, serial),
            Event::Leave { .. } => {
                self.rt.app.lost_focus();
                self.repeat = None;
                self.mask = 0;
            }
            _ => {}
        }
    }

    fn keymap(&mut self, fd: File, size: u32) {
        let Ok(bytes) = read_keymap(&fd, size) else {
            return;
        };
        let mut builder = Context::builder();
        builder.clear();
        builder.enable_environment(false);
        let bytes = bytes.strip_suffix(&[0]).unwrap_or(&bytes);
        match builder.build().keymap_from_bytes(Vec::new(), None, bytes) {
            Ok(map) => self.keys = Some(map.to_builder().build_lookup_table()),
            Err(e) => eprintln!("Tasker · ошибка раскладки XKB · {e}"),
        }
    }

    fn keystroke(&mut self, key: u32, state: wl_keyboard::KeyState, serial: u32) {
        self.last_serial = serial;
        if state == wl_keyboard::KeyState::Pressed {
            self.repeat = None;
            if self.key(key) && self.repeat_rate > 0 {
                self.repeat = Some((
                    key,
                    Instant::now() + Duration::from_millis(self.repeat_delay as u64),
                ));
            }
        } else if self.repeat.is_some_and(|(k, _)| k == key) {
            self.repeat = None;
        }
    }
}
fn read_keymap(file: &File, size: u32) -> io::Result<Vec<u8>> {
    if !(1..=8 * 1024 * 1024).contains(&size) {
        return Err(io::Error::other("Некорректный размер раскладки"));
    }
    // Compositors may pass duplicates of the same memfd to all clients.
    // Always start at offset zero and leave the shared file offset alone.
    let mut bytes = vec![0; size as usize];
    file.read_exact_at(&mut bytes, 0)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, SeekFrom};
    #[test]
    fn keymap_read_preserves_shared_offset() {
        let mut file = File::open(std::env::current_exe().unwrap()).unwrap();
        let end = file.seek(SeekFrom::End(0)).unwrap();
        assert_eq!(read_keymap(&file, 4).unwrap(), b"\x7fELF");
        assert_eq!(
            read_keymap(&file.try_clone().unwrap(), 4).unwrap(),
            b"\x7fELF"
        );
        assert_eq!(file.stream_position().unwrap(), end);
        assert!(read_keymap(&file, u32::MAX).is_err());
    }
}

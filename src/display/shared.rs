use crate::ui::{Key, Mods};
use kbvm::{GroupIndex, Keycode, ModifierMask, lookup::LookupTable};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr::NonNull;

pub(super) fn lookup(keys: &LookupTable, code: Keycode, group: u32, mask: u32) -> Option<Key> {
    let lookup = keys.lookup(GroupIndex(group), ModifierMask(mask), code);
    let entry = lookup.into_iter().next()?;
    Some(Key {
        sym: entry.keysym(),
        ch: entry.char(),
        code: code.to_evdev(),
        mods: Mods::from_mask(mask),
    })
}

/// One anonymous shared mapping per in-flight buffer. No files on disk.
pub(super) struct Mapping {
    pub fd: OwnedFd,
    addr: NonNull<u8>,
    pub len: usize,
}
pub(super) fn buffer_len(w: u32, h: u32) -> io::Result<usize> {
    let len = u64::from(w).saturating_mul(h as u64).saturating_mul(4);
    if !(4..=512 * 1024 * 1024).contains(&len) {
        return Err(io::Error::other("Некорректный размер окна"));
    }
    Ok(len as usize)
}
fn shared_file(len: usize) -> io::Result<OwnedFd> {
    // SAFETY: memfd_create takes a terminated string. A new FD is taken
    // into OwnedFd before resizing and sealing the file against size changes.
    unsafe {
        let raw = libc::memfd_create(
            c"tasker-buffer".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        );
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = OwnedFd::from_raw_fd(raw);
        if libc::ftruncate(fd.as_raw_fd(), len as libc::off_t) != 0 {
            return Err(io::Error::last_os_error());
        }
        if libc::fcntl(
            raw,
            libc::F_ADD_SEALS,
            libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL,
        ) < 0
        {
            return Err(io::Error::last_os_error());
        }

        Ok(fd)
    }
}

impl Mapping {
    pub fn new(w: u32, h: u32) -> io::Result<Self> {
        let len = buffer_len(w, h)?;
        let fd = shared_file(len)?;
        // SAFETY: shared_file allocated and sealed exactly len bytes.
        unsafe {
            let p = libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            );
            if p == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            let Some(addr) = NonNull::new(p.cast()) else {
                libc::munmap(p, len);
                return Err(io::Error::other("mmap returned zero"));
            };
            Ok(Self { fd, addr, len })
        }
    }
    pub fn read_only(&self) -> &[u8] {
        // SAFETY: this mapping is readable for its full lifetime. The compositor
        // has read-only access while displaying an attached wl_shm buffer.
        unsafe { std::slice::from_raw_parts(self.addr.as_ptr(), self.len) }
    }
    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: caller only paints into a buffer released by the display.
        // The lifetime cannot exceed this mapping's exclusive borrow.
        unsafe { std::slice::from_raw_parts_mut(self.addr.as_ptr(), self.len) }
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: addr and len are the original mmap return value and size.
        unsafe {
            libc::munmap(self.addr.as_ptr().cast(), self.len);
        }
    }
}

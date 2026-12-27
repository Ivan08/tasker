//! Read procfs links relative to the same open directory used for enumeration.
//! This avoids resolving /proc/<pid>/fd and allocating paths for every file.
use std::ffi::{CStr, CString};
use std::ptr::NonNull;

pub(super) struct Directory(NonNull<libc::DIR>);

impl Directory {
    pub fn open(pid: u32) -> Option<Self> {
        let path = CString::new(format!("/proc/{pid}/fd")).ok()?;
        // SAFETY: path is NUL terminated. A successful call transfers
        // ownership of the stream to Directory, which closes it on drop.
        NonNull::new(unsafe { libc::opendir(path.as_ptr()) }).map(Self)
    }

    fn next_name(&mut self) -> Option<&CStr> {
        // SAFETY: only this thread owns the stream. The returned d_name is
        // NUL terminated and borrowed until the next call or closedir.
        unsafe {
            let entry = libc::readdir(self.0.as_ptr());
            if entry.is_null() {
                return None;
            }
            Some(CStr::from_ptr((&raw const (*entry).d_name).cast()))
        }
    }

    pub fn visit(&mut self, mut link: impl FnMut(&CStr, &[u8])) {
        // SAFETY: the live directory owns this descriptor throughout the loop.
        let fd = unsafe { libc::dirfd(self.0.as_ptr()) };
        // A socket:[u64] fits in 29 bytes. For a device we only need the
        // /dev/dri/ prefix. readlinkat returns a length without a terminator.
        let mut buf = [0u8; 32];
        while let Some(name) = self.next_name() {
            if !name.to_bytes().first().is_some_and(u8::is_ascii_digit) {
                continue;
            }
            // SAFETY: name is valid until the next readdir, and buf is
            // writable for exactly buf.len() bytes.
            let n =
                unsafe { libc::readlinkat(fd, name.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
            if n > 0 {
                link(name, &buf[..n as usize]);
            }
        }
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        // SAFETY: self owns the stream and no borrowed entry survives drop.
        unsafe { libc::closedir(self.0.as_ptr()) };
    }
}

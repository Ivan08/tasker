//! NVIDIA RM user shared data (RUSD). The ABI definitions are in
//! NVIDIA/open-gpu-kernel-modules: nvos.h, class/cl00de.h, ctrl0000gpu.h,
//! ctrl2080fb.h, ctrl2080gpu.h and nv-unix-nvos-params-wrappers.h.
//!
//! Only allocate a per-client view of public telemetry and map it read-only.
//! Never change clocks, fan settings, power, or the driver's sampling period.
//! No NVML, dynamic loader, commands or daemons are involved.
use super::Gpu;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::ptr::NonNull;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

mod clients;
mod driver;
mod freshness;
mod layout;
mod region;
mod telemetry;
#[cfg(test)]
mod tests;

use driver::Client;
use freshness::{Freshness, Moment};
use layout::Layout;
use region::Region;

pub(super) struct Monitor {
    client: Client,
    layout: Layout,
    ptr: NonNull<u8>,
    address: u64,
    _map: File,
    capacity: Option<u64>,
    freshness: Freshness,
}

impl Monitor {
    pub fn new(gpu: &Gpu, minor: u32) -> Option<Self> {
        let layout = Layout::new(&gpu.version)?;
        let client = Client::new(minor, &gpu.pci, layout)?;

        let (file, address) = client.map(layout.len)?;
        // SAFETY: the previous call bound this descriptor to NV00DE_SHARED_DATA.
        // PROT_READ and the RM read-only flag prevent all writes.
        let mem = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                layout.len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        let ptr = NonNull::new(mem.cast()).filter(|_| mem != libc::MAP_FAILED);
        let Some(ptr) = ptr else {
            if mem.is_null() {
                // SAFETY: mmap succeeded but address zero cannot back a NonNull.
                unsafe {
                    libc::munmap(mem, layout.len);
                }
            }
            client.unmap(address);
            return None;
        };
        let capacity = client.vram(layout.series);
        Some(Self {
            client,
            layout,
            ptr,
            address,
            _map: file,
            capacity,
            freshness: Freshness::default(),
        })
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: the mapping is owned by this object and is never handed out.
        unsafe {
            libc::munmap(self.ptr.as_ptr().cast(), self.layout.len);
        }

        self.client.unmap(self.address);
    }
}

impl Monitor {
    pub fn sample(&self, g: &mut Gpu, detail: bool) {
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        g.vram = self.capacity;
        Region {
            ptr: self.ptr,
            len: self.layout.len,
            now: Moment {
                wall,
                at: Instant::now(),
            },
            freshness: &self.freshness,
        }
        .read_into(self.layout, g, detail);
        if detail {
            self.client.memory(g);
        }
    }
}

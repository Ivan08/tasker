use super::{Gpu, Layout};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
const CTL: &str = "/dev/nvidiactl";
const DEVICE: u32 = 1;
const SUBDEVICE: u32 = 2;
const SHARED: u32 = 3;
const ALLOC: u8 = 0x2b;
const CONTROL: u8 = 0x2a;
const CLASS_SUBDEVICE: u32 = 0x2080;
const USER_SHARED_DATA: u32 = 0xde;
const REGISTER_FD: u8 = 201;
// NVOS21 (allocate) and NVOS54 (control) have the same envelope on x86-64.
#[repr(C)]
struct Request {
    args: [u32; 4],
    data: u64,
    len: u32,
    status: u32,
}

// NVOS33 wrapped with a dedicated mmap file descriptor. Padding is explicit.
#[repr(C)]
struct Map {
    handles: [u32; 3],
    pad: u32,
    offset: u64,
    length: u64,
    address: u64,
    status: u32,
    flags: u32,
    fd: i32,
    pad2: u32,
}
#[repr(C)]
struct Unmap {
    handles: [u32; 3],
    pad: u32,
    address: u64,
    status: u32,
    flags: u32,
}

// NV2080_CTRL_GPU_PID_INFO. No process names or other pointers are exchanged.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PidInfo {
    pid: u32,
    index: u32,
    status: u32,
    pad: u32,
    private: u64,
    shared_owned: u64,
    shared_duplicate: u64,
    protected: [u64; 3],
    subscription: [u32; 2],
}
#[repr(C)]
struct ProcessMemory {
    count: u32,
    pad: u32,
    items: [PidInfo; 200],
}

const _: () = {
    assert!(size_of::<Request>() == 32);
    assert!(size_of::<Map>() == 56);
    assert!(size_of::<Unmap>() == 32);
    assert!(size_of::<ProcessMemory>() == 14408);
};

fn open(path: &str) -> Option<File> {
    // RM requires an O_RDWR control descriptor even for read-only telemetry.
    let f = File::options()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .ok()?;
    f.metadata().ok()?.file_type().is_char_device().then_some(f)
}
fn ioctl<T>(fd: &File, cmd: u8, data: &mut T) -> Option<()> {
    let code = 0xc000_4600u32 | (size_of::<T>() as u32) << 16 | u32::from(cmd);
    // SAFETY: this module only uses the fixed-size Linux NVIDIA ioctl
    // structures listed above or plain arrays of integers. Their sizes are
    // encoded in the request and all mutable storage outlives the ioctl.
    let ret = unsafe { libc::ioctl(fd.as_raw_fd(), code as _, std::ptr::from_mut(data)) };
    (ret == 0).then_some(())
}
fn request<T>(file: &File, op: u8, args: [u32; 4], params: &mut T) -> Option<u32> {
    let mut r = Request {
        args,
        data: std::ptr::from_mut(params) as u64,
        len: size_of::<T>() as u32,
        status: u32::MAX,
    };
    ioctl(file, op, &mut r)?;
    (r.status == 0).then_some(r.args[2])
}

pub(super) struct Client {
    ctl: File,
    root: u32,
    _device: File,
}

impl Client {
    pub fn new(minor: u32, pci: &str, layout: Layout) -> Option<Self> {
        let ctl = open(CTL)?;
        let device = open(&format!("/dev/nvidia{minor}"))?;
        ioctl(&device, REGISTER_FD, &mut ctl.as_raw_fd())?;
        // NV01_ROOT_CLIENT handle returned in hObjectNew.
        let root = if layout.series >= 570 {
            request(&ctl, ALLOC, [0, 0, 0, 0x41], &mut [0u64; 15])?
        } else {
            request(&ctl, ALLOC, [0, 0, 0, 0x41], &mut [0u32; 27])?
        };
        let c = Self {
            ctl,
            root,
            _device: device,
        };

        let id = c.device_id(pci)?;
        let mut info = [id, 0, 0, 0, 0, 0, 0, 0];
        c.get(root, 0x205, &mut info)?;
        let mut args = [0u32; 14]; // NV0080_ALLOC_PARAMETERS
        args[0] = info[2];
        args[1] = root;
        c.alloc(root, DEVICE, 0x80, &mut args)?;
        c.alloc(DEVICE, SUBDEVICE, CLASS_SUBDEVICE, &mut info[3])?;
        c.alloc(SUBDEVICE, SHARED, USER_SHARED_DATA, &mut layout.polls())?;
        Some(c)
    }

    fn device_id(&self, pci: &str) -> Option<u32> {
        // Resolve the PCI address. Neither a DRM card number nor a device
        // minor is guaranteed to match the RM device instance.
        let mut ids = [u32::MAX; 32];
        self.get(self.root, 0x201, &mut ids)?;
        ids.into_iter()
            .take_while(|id| *id != u32::MAX)
            .find(|&id| {
                let mut slot = [id, 0, 0];
                self.get(self.root, 0x21b, &mut slot).is_some()
                    && format!(
                        "{:04x}:{:02x}:{:02x}.0",
                        slot[1],
                        slot[2] & 0xffff,
                        slot[2] >> 16
                    ) == pci
            })
    }
    fn alloc<T>(&self, parent: u32, handle: u32, class: u32, data: &mut T) -> Option<u32> {
        request(&self.ctl, ALLOC, [self.root, parent, handle, class], data)
    }
    fn get<T>(&self, object: u32, cmd: u32, data: &mut T) -> Option<u32> {
        request(&self.ctl, CONTROL, [self.root, object, cmd, 0], data)
    }
    pub fn vram(&self, series: u32) -> Option<u64> {
        match series {
            550 | 555 => self.capacity::<111>(),
            560 | 565 | 570 | 575 => self.capacity::<115>(),
            _ => self.capacity::<257>(),
        }
    }

    fn capacity<const N: usize>(&self) -> Option<u64> {
        // NV2080_CTRL_FB_INFO_INDEX_TOTAL_RAM_SIZE, in KiB.
        let mut data = [0u32; N];
        data[0] = 1;
        data[1] = 8;
        self.get(SUBDEVICE, 0x20801303, &mut data)?;
        (data[2] > 0 && data[2] != u32::MAX).then_some(u64::from(data[2]) * 1024)
    }
    pub fn memory(&self, g: &mut Gpu) {
        let mut pids = [0u32; 953];
        pids[1] = CLASS_SUBDEVICE;
        if self.get(SUBDEVICE, 0x2080018d, &mut pids).is_none() {
            return;
        }
        let Some(list) = pids[3..].get(..pids[2] as usize) else {
            return;
        };
        for chunk in list.chunks(200) {
            let mut m = ProcessMemory {
                count: chunk.len() as u32,
                pad: 0,
                items: [PidInfo::default(); 200],
            };
            for (p, &pid) in m.items.iter_mut().zip(chunk) {
                p.pid = pid;
            }
            if self.get(SUBDEVICE, 0x2080018e, &mut m).is_none() {
                continue;
            }
            for entry in m.items.iter().take(m.count as usize) {
                if entry.status != 0 || entry.pid == 0 || entry.pid == u32::MAX {
                    continue;
                }
                // Duplicated buffers belong to the exporting process.
                if let Some(size) = entry.private.checked_add(entry.shared_owned)
                    && size > 0
                {
                    g.clients.entry(entry.pid).or_default().memory = Some(size);
                }
            }
        }
    }

    pub fn map(&self, len: usize) -> Option<(File, u64)> {
        let file = open(CTL)?;
        let mut map = Map {
            handles: [self.root, SUBDEVICE, SHARED],
            pad: 0,
            offset: 0,
            length: len as u64,
            address: 0,
            status: u32::MAX,
            flags: 1,
            fd: file.as_raw_fd(),
            pad2: 0,
        };
        ioctl(&self.ctl, 0x4e, &mut map)?;
        if map.status != 0 {
            return None;
        }

        Some((file, map.address))
    }

    pub fn unmap(&self, address: u64) {
        let mut u = Unmap {
            handles: [self.root, SUBDEVICE, SHARED],
            pad: 0,
            address,
            status: 0,
            flags: 0,
        };
        let _ = ioctl(&self.ctl, 0x4f, &mut u);
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Releasing the client also releases all child objects and poll masks.
        let _ = ioctl(&self.ctl, 0x29, &mut [self.root, 0, self.root, 0]);
    }
}

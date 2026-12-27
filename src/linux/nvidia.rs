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
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::ptr::NonNull;
use std::sync::atomic::{Ordering, fence};
use std::time::{SystemTime, UNIX_EPOCH};

const CTL: &str = "/dev/nvidiactl";
const DEVICE: u32 = 1;
const SUBDEVICE: u32 = 2;
const SHARED: u32 = 3;
const ALLOC: u8 = 0x2b;
const CONTROL: u8 = 0x2a;
const CLASS_SUBDEVICE: u32 = 0x2080;
const USER_SHARED_DATA: u32 = 0xde;
const REGISTER_FD: u8 = 201;
const POLL_CLOCK: u64 = 1;
const POLL_PERF: u64 = 2;
const POLL_POWER: u64 = 8;
const POLL_THERMAL: u64 = 16;
const POLL_FAN: u64 = 64;
const POLL_CLIENTS: u64 = 128;
const SEQ_START: u64 = 0xff00_0000_0000_0000;

// Member offsets in NV00DE_SHARED_DATA. The driver occasionally backports
// changes within a release series. Never interpret an unknown driver layout.
#[derive(Clone, Copy)]
struct Layout {
    series: u32,
    len: usize,
    pma: usize,
    clock: usize,
    perf: usize,
    state: usize,
    power: usize,
    fan: Option<usize>,
    clients: Option<usize>,
}

impl Layout {
    fn new(version: &str) -> Option<Self> {
        let mut parts = version.split('.');
        let series = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next()?.parse::<u32>().ok()?;
        // Offsets checked against NVIDIA's corresponding release tags.
        let (len, perf, state, power) = match series {
            550 => (320, 72, 192, 280),
            555 => (368, 72, 224, 312),
            560 => (392, 112, 264, 352),
            565 => (448, 112, 264, 352),
            570 => (464, 112, 264, 368),
            575 => (2464, 1976, 2128, 2280),
            580 if minor < 159 => (2600, 1976, 2264, 2416),
            580 => (2608, 1976, 2264, 2424),
            590 => (3144, 1992, 2280, 2432),
            595 if minor < 71 => (3144, 1992, 2280, 2432),
            595 | 610 => (3152, 1992, 2280, 2440),
            615 | 620 | 621 => (3184, 1992, 2280, 2472),
            _ => return None,
        };
        Some(Self {
            series,
            len,
            perf,
            state,
            power,
            pma: match series {
                550 | 555 => 0,
                560 => 32,
                _ => 16,
            },
            clock: if series >= 560 { 72 } else { 32 },
            fan: (series >= 575).then_some(power + 112),
            clients: (series >= 590).then_some(power + 184),
        })
    }

    fn polls(self) -> u64 {
        let mut mask = POLL_CLOCK | POLL_PERF | POLL_POWER | POLL_THERMAL;
        if self.fan.is_some() {
            mask |= POLL_FAN;
        }
        if self.clients.is_some() {
            mask |= POLL_CLIENTS;
        }
        mask
    }
}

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

struct Client {
    ctl: File,
    root: u32,
    _device: File,
}

impl Client {
    fn new(minor: u32, pci: &str, layout: Layout) -> Option<Self> {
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
        // Resolve the PCI address. Neither a DRM card number nor a device
        // minor is guaranteed to match the RM device instance.
        let mut ids = [u32::MAX; 32];
        c.get(root, 0x201, &mut ids)?;
        let id = ids
            .into_iter()
            .take_while(|id| *id != u32::MAX)
            .find(|&id| {
                let mut slot = [id, 0, 0];
                c.get(root, 0x21b, &mut slot).is_some()
                    && format!(
                        "{:04x}:{:02x}:{:02x}.0",
                        slot[1],
                        slot[2] & 0xffff,
                        slot[2] >> 16
                    ) == pci
            })?;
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
    fn alloc<T>(&self, parent: u32, handle: u32, class: u32, data: &mut T) -> Option<u32> {
        request(&self.ctl, ALLOC, [self.root, parent, handle, class], data)
    }
    fn get<T>(&self, object: u32, cmd: u32, data: &mut T) -> Option<u32> {
        request(&self.ctl, CONTROL, [self.root, object, cmd, 0], data)
    }
    fn capacity<const N: usize>(&self) -> Option<u64> {
        // NV2080_CTRL_FB_INFO_INDEX_TOTAL_RAM_SIZE, in KiB.
        let mut data = [0u32; N];
        data[0] = 1;
        data[1] = 8;
        self.get(SUBDEVICE, 0x20801303, &mut data)?;
        (data[2] > 0 && data[2] != u32::MAX).then_some(u64::from(data[2]) * 1024)
    }
    fn memory(&self, g: &mut Gpu) {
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
}

impl Drop for Client {
    fn drop(&mut self) {
        // Releasing the client also releases all child objects and poll masks.
        let _ = ioctl(&self.ctl, 0x29, &mut [self.root, 0, self.root, 0]);
    }
}

pub(super) struct Monitor {
    client: Client,
    layout: Layout,
    ptr: NonNull<u8>,
    address: u64,
    _map: File,
    capacity: Option<u64>,
}

impl Monitor {
    pub fn new(gpu: &Gpu, minor: u32) -> Option<Self> {
        let layout = Layout::new(&gpu.version)?;
        let client = Client::new(minor, &gpu.pci, layout)?;
        let file = open(CTL)?;
        let mut map = Map {
            handles: [client.root, SUBDEVICE, SHARED],
            pad: 0,
            offset: 0,
            length: layout.len as u64,
            address: 0,
            status: u32::MAX,
            flags: 1,
            fd: file.as_raw_fd(),
            pad2: 0,
        };
        ioctl(&client.ctl, 0x4e, &mut map)?;
        if map.status != 0 {
            return None;
        }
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
        if mem == libc::MAP_FAILED {
            return None;
        }
        let ptr = NonNull::new(mem.cast())?;
        let capacity = match layout.series {
            550 | 555 => client.capacity::<111>(),
            560 | 565 | 570 | 575 => client.capacity::<115>(),
            _ => client.capacity::<257>(),
        };
        Some(Self {
            client,
            layout,
            ptr,
            address: map.address,
            _map: file,
            capacity,
        })
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: the mapping is owned by this object and is never handed out.
        unsafe {
            libc::munmap(self.ptr.as_ptr().cast(), self.layout.len);
        }
        let mut u = Unmap {
            handles: [self.client.root, SUBDEVICE, SHARED],
            pad: 0,
            address: self.address,
            status: 0,
            flags: 0,
        };
        let _ = ioctl(&self.client.ctl, 0x4f, &mut u);
    }
}

/// Only read the integer fields needed for one metric, never form a Rust
/// reference to memory being updated by the driver.
struct Region {
    ptr: NonNull<u8>,
    len: usize,
    now: u64,
}

fn valid_stamp(stamp: u64, now: u64) -> bool {
    if stamp >= SEQ_START {
        return stamp & 1 == 0;
    }
    stamp != 0 && stamp.abs_diff(now) < 5_000_000_000
}

impl Region {
    fn block<const N: usize>(&self, offset: usize) -> Option<[u32; N]> {
        self.stamped_block(offset).map(|(_, words)| words)
    }

    fn stamped_block<const N: usize>(&self, offset: usize) -> Option<(u64, [u32; N])> {
        let end = offset.checked_add(8 + size_of::<[u32; N]>())?;
        if end > self.len || !offset.is_multiple_of(8) {
            return None;
        }
        // SAFETY: integer arrays accept all bit patterns. The mapping is
        // page-aligned, the range was checked above, and is live for this
        // call. Use the timestamp/fence protocol of RUSD_READ_DATA.
        unsafe {
            let p = self.ptr.as_ptr().add(offset);
            for _ in 0..10 {
                let stamp = p.cast::<u64>().read_volatile();
                if stamp == 0 {
                    return None;
                }
                if !valid_stamp(stamp, self.now) {
                    continue;
                }
                fence(Ordering::Acquire);
                let data = p.add(8).cast::<[u32; N]>().read_volatile();
                fence(Ordering::Acquire);
                if stamp == p.cast::<u64>().read_volatile() {
                    return Some((stamp, data));
                }
            }
        }
        None
    }

    fn legacy_memory(&self) -> Option<(u64, u64)> {
        if self.len < 32 {
            return None;
        }
        // SAFETY: R550 and R555 use a common sequence number for the
        // initial 32 bytes instead of the later per-field timestamps.
        let p = self.ptr.cast::<u64>().as_ptr();
        unsafe {
            let seq = p.read_volatile();
            const BASE: u64 = 1 << 20;
            if seq % (BASE - 1) != (BASE - seq % BASE) % BASE {
                return None;
            }
            fence(Ordering::Acquire);
            let pair = (p.add(2).read_volatile(), p.add(3).read_volatile());
            fence(Ordering::Acquire);
            (seq == p.read_volatile()).then_some(pair)
        }
    }

    fn read_into(&self, l: Layout, g: &mut Gpu, detail: bool) {
        let memory = if l.pma == 0 {
            self.legacy_memory()
        } else {
            self.block::<4>(l.pma)
                .map(|[a, b, c, d]| (wide(a, b), wide(c, d)))
        };
        if let Some((available, free)) = memory
            && available > 0
            && free <= available
            && available <= g.vram.unwrap_or(1 << 44)
        {
            g.vram_used = Some(available - free);
            g.vram_reserved = g.vram.map(|total| total - available);
            g.vram.get_or_insert(available);
        }
        if let Some([a, b, c, d]) = self.block(l.clock) {
            (g.mhz, g.memory_mhz) = if l.series >= 590 {
                (mhz(a, Some(b)), mhz(c, Some(d)))
            } else {
                (mhz(a, None), mhz(b, None))
            };
        }
        if l.series == 550 {
            if let Some([x]) = self.block(l.perf) {
                g.busy = percentage(x & 255);
                g.mem_busy = percentage(x >> 8 & 255);
            }
        } else if let Some(values) = self.block::<10>(l.perf) {
            g.busy = percentage(values[0]);
            g.mem_busy = percentage(values[1]);
            for (name, engine) in ["nvenc", "nvdec", "nvjpg", "nvofa"]
                .into_iter()
                .zip(values[2..].as_chunks::<2>().0)
            {
                if engine[1] > 0
                    && let Some(v) = percentage(engine[0])
                {
                    g.engines.push((name.into(), v));
                }
            }
        }
        if let Some([state]) = self.block(l.state)
            && state.is_power_of_two()
            && state.trailing_zeros() <= 15
        {
            g.pstate = Some(state.trailing_zeros());
        }
        g.power_cap = self.block::<2>(l.state + 16).and_then(|a| watts(a[1]));
        g.temp = self.block::<1>(l.state + 32).and_then(|[x]| temp(x));
        if l.series >= 570 {
            g.memory_temp = self.block::<1>(l.state + 48).and_then(|[x]| temp(x));
        }
        g.watts = self
            .block::<1>(l.power)
            .and_then(|[p]| watts(p))
            .or_else(|| self.block::<1>(l.power + 24).and_then(|[p]| watts(p)));
        if let Some(offset) = l.fan
            && let Some(values) = self.block::<16>(offset)
        {
            g.fan_rpm = values
                .into_iter()
                .filter(|x| *x > 0 && *x < 100_000)
                .max()
                .map(u64::from);
        }
        if detail
            && let Some(offset) = l.clients
            && let Some((published, data)) = self.stamped_block::<130>(offset)
        {
            // The driver publishes all five samples together. Its timestamps
            // can lag the host clock by over a second. Expiring individual
            // entries against each UI poll changes the average mid-batch and
            // can drop the PID completely before the next publication.
            let reference = if published < SEQ_START {
                published // already checked for freshness by stamped_block
            } else {
                // Sequence-only blocks carry real timestamps in the samples.
                let Some(newest) = data
                    .as_chunks::<26>()
                    .0
                    .iter()
                    .map(|s| wide(s[0], s[1]))
                    .filter(|&t| t < SEQ_START && valid_stamp(t, self.now))
                    .max()
                else {
                    return;
                };
                newest
            };
            assign_samples(&data, reference, g);
        }
    }
}

fn wide(a: u32, b: u32) -> u64 {
    u64::from(a) | (u64::from(b) << 32)
}
fn temp(raw: u32) -> Option<f64> {
    let value = f64::from(raw as i32) / 256.;
    (value > 0. && value < 200.).then_some(value)
}
fn watts(raw: u32) -> Option<f64> {
    (raw > 0 && raw < 10_000_000).then_some(f64::from(raw) / 1000.)
}
fn percentage(raw: u32) -> Option<f64> {
    (raw <= 100).then_some(f64::from(raw))
}
fn mhz(target: u32, khz: Option<u32>) -> Option<u64> {
    let n = khz
        .filter(|v| *v > 0 && *v < 100_000_000)
        .map(|v| v / 1000)
        .unwrap_or(target);
    (n > 0 && n < 100_000).then_some(u64::from(n))
}

fn assign_samples(data: &[u32; 130], reference: u64, g: &mut Gpu) {
    // Five samples covering approximately one second. A PID is sampled
    // per engine, so this is a statistical estimate, not exact elapsed time.
    let mut by_engine = std::collections::BTreeMap::<(u32, usize), u32>::new();
    let mut count = 0u32;
    for frame in data.as_chunks::<26>().0 {
        let stamp = wide(frame[0], frame[1]);
        if stamp == 0 || stamp.abs_diff(reference) > 2_000_000_000 {
            continue;
        }
        count += 1;
        // Skip frame-buffer traffic. For each task show the busiest of
        // graphics, video encode/decode, JPEG and optical flow.
        for (engine, &[load, _, pid, _]) in frame[6..].as_chunks::<4>().0.iter().enumerate() {
            if pid == 0 || pid == u32::MAX || load > 10000 {
                continue;
            }
            *by_engine.entry((pid, engine)).or_default() += load;
        }
    }
    for ((pid, _), load) in by_engine {
        let percent = f64::from(load) / f64::from(count * 100);
        let entry = g.clients.entry(pid).or_default();
        entry.busy = Some(percent.max(entry.busy.unwrap_or_default()));
    }
}

impl Monitor {
    pub fn sample(&self, g: &mut Gpu, detail: bool) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        g.vram = self.capacity;
        Region {
            ptr: self.ptr,
            len: self.layout.len,
            now,
        }
        .read_into(self.layout, g, detail);
        if detail {
            self.client.memory(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_versions_and_backports() {
        assert_eq!(Layout::new("595.112.07").unwrap().clients, Some(2624));
        assert_eq!(Layout::new("595.58.03").unwrap().clients, Some(2616));
        assert_eq!(Layout::new("580.126.09").unwrap().power, 2416);
        assert_eq!(Layout::new("580.196.11").unwrap().power, 2424);
        assert!(Layout::new("999.01").is_none());
        assert!(Layout::new("").is_none());
    }
    #[test]
    fn reject_invalid_and_stale_sequences() {
        assert!(!valid_stamp(0, 0));
        assert!(!valid_stamp(u64::MAX, 0));
        assert!(!valid_stamp(SEQ_START + 1, 0));
        assert!(valid_stamp(SEQ_START + 4, 0));
        assert!(!valid_stamp(123, 10_000_000_000));
    }
    #[test]
    fn interpret_layout_and_filter_sentinels() {
        let mut words = [0u64; 394];
        let now = 100_000_000_000;
        let l = Layout::new("595.112.07").unwrap();
        words[2] = SEQ_START + 4;
        words[3] = 15984 << 20;
        words[4] = 15185 << 20;
        words[1992 / 8] = now;
        words[2000 / 8] = 23 | (52 << 32);
        words[2312 / 8] = now;
        words[2320 / 8] = 66 * 256;
        words[2440 / 8] = now;
        words[2448 / 8] = 22400;
        words[2280 / 8] = now;
        words[2288 / 8] = 256;
        let mut g = Gpu {
            vram: Some(16384 << 20),
            ..Default::default()
        };
        let r = Region {
            ptr: NonNull::from(&mut words).cast(),
            len: l.len,
            now,
        };
        r.read_into(l, &mut g, false);
        assert_eq!(
            (g.busy, g.mem_busy, g.temp, g.watts, g.pstate),
            (Some(23.), Some(52.), Some(66.), Some(22.4), Some(8))
        );
        assert_eq!(g.vram_used, Some(799 << 20));
        assert_eq!(g.vram_reserved, Some(400 << 20));
        assert_eq!(r.block::<2>(l.len - 8), None);
        assert_eq!(r.block::<1>(3), None);
        assert_eq!(watts(u32::MAX), None);
        assert_eq!(mhz(u32::MAX, Some(u32::MAX)), None);
    }
    #[test]
    fn client_samples_are_time_weighted_and_not_summed_across_engines() {
        let mut data = [0u32; 130];
        let now = 1_000_000_000;
        data[0] = now;
        data[6] = 10000;
        data[8] = 42;
        data[10] = 8000;
        data[12] = 42;
        data[26] = now - 200_000_000;
        data[32] = 4000;
        data[34] = 17;
        let mut g = Gpu::default();
        assign_samples(&data, now as u64, &mut g);
        assert_eq!(g.clients[&42].busy, Some(50.));
        assert_eq!(g.clients[&17].busy, Some(20.));
    }

    #[test]
    fn client_batch_stays_consistent_between_polls_and_expires_as_a_unit() {
        let l = Layout::new("595.112.07").unwrap();
        let index = l.clients.unwrap() / 8;
        let published = 100_000_000_000u64;
        let mut words = [0u64; 394];
        for i in 0..5 {
            let base = index + 1 + 13 * i;
            words[base] = published - 900_000_000 + i as u64 * 200_000_000;
            words[base + 3] = (i as u64 + 1) * 1000;
            words[base + 4] = 42;
        }
        let mut busy = |header, age| {
            words[index] = header;
            let region = Region {
                ptr: NonNull::from(&mut words).cast(),
                len: l.len,
                now: published + age,
            };
            let mut gpu = Gpu::default();
            region.read_into(l, &mut gpu, true);
            gpu.clients.get(&42).and_then(|c| c.busy)
        };
        // A 500 ms GUI interval can see the same delayed driver batch twice.
        for stamp in [published, SEQ_START + 4] {
            for age in [1_450_000_000, 1_950_000_000, 2_450_000_000] {
                assert_eq!(busy(stamp, age), Some(30.));
            }
            assert_eq!(busy(stamp, 5_100_000_000), None);
        }
        // Do not attribute an old client's readings to a fresh publication.
        assert_eq!(busy(published + 3_000_000_000, 3_000_000_000), None);
        assert_eq!(busy(SEQ_START + 3, 0), None);
    }
}

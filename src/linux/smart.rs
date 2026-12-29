//! Read a single controller-wide NVMe SMART log on explicit request.
//! No periodic device opens, privilege helpers, vendor-specific or write commands.
use crate::lang::tr;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};

#[derive(Default, Debug)]
pub struct Smart {
    pub warnings: u8,
    pub temperature: Option<u16>,
    pub spare: u8,
    pub threshold: u8,
    pub used: u8,
    pub bytes_read: u128,
    pub bytes_written: u128,
    pub power_cycles: u128,
    pub hours: u128,
    pub unsafe_shutdowns: u128,
    pub media_errors: u128,
    pub errors: u128,
}

fn parse(data: &[u8; 512]) -> Smart {
    let count = |i: usize| u128::from_le_bytes(data[i..i + 16].try_into().unwrap());
    let kelvin = u16::from_le_bytes([data[1], data[2]]);
    Smart {
        warnings: data[0],
        temperature: kelvin.checked_sub(273),
        spare: data[3],
        threshold: data[4],
        used: data[5],
        bytes_read: count(32).saturating_mul(512_000),
        bytes_written: count(48).saturating_mul(512_000),
        power_cycles: count(112),
        hours: count(128),
        unsafe_shutdowns: count(144),
        media_errors: count(160),
        errors: count(176),
    }
}

// Layout of linux/nvme_ioctl.h nvme_passthru_cmd on Linux x86_64.
#[derive(Default)]
#[repr(C)]
struct LogRequest {
    opcode: u8,
    flags: u8,
    reserved: u16,
    nsid: u32,
    cdw2: u32,
    cdw3: u32,
    metadata: u64,
    addr: u64,
    metadata_len: u32,
    data_len: u32,
    cdw10: u32,
    cdw11: u32,
    cdw12: u32,
    cdw13: u32,
    cdw14: u32,
    cdw15: u32,
    timeout_ms: u32,
    result: u32,
}
const _: () = assert!(size_of::<LogRequest>() == 72);

fn controller(name: &str) -> Option<String> {
    let (index, ns) = name.strip_prefix("nvme")?.split_once('n')?;
    if index.is_empty()
        || ns.is_empty()
        || !index.bytes().chain(ns.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(format!("/dev/nvme{index}"))
}

pub fn read_smart(name: &str) -> io::Result<Smart> {
    let path =
        controller(name).ok_or_else(|| io::Error::other(tr("Доступно для контроллеров NVMe")))?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.file_type().is_char_device() {
        return Err(io::Error::other(tr("Ожидалось устройство NVMe")));
    }
    let mut data = [0u8; 512];
    let mut req = LogRequest {
        opcode: 0x02,
        nsid: u32::MAX,
        addr: data.as_mut_ptr() as u64,
        data_len: 512,
        // Get Log Page, 128 dwords (zero based), retain asynchronous events,
        // SMART/Health Information log id 02.
        cdw10: (127 << 16) | (1 << 15) | 2,
        timeout_ms: 1800,
        ..Default::default()
    };
    // SAFETY: this is _IOWR('N', 0x41, struct nvme_passthru_cmd). Both req and
    // its pointed-to 512-byte output buffer remain valid through the ioctl.
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), 0xc048_4e41u32 as _, &raw mut req) };
    match rc {
        0 => Ok(parse(&data)),
        -1 => Err(io::Error::last_os_error()),
        n => Err(io::Error::other(crate::local_format!(
            "Статус NVMe 0x{n:x}",
            "NVMe status 0x{n:x}"
        ))),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_device_names() {
        assert_eq!(controller("nvme12n2").as_deref(), Some("/dev/nvme12"));
        for wrong in [
            "sda",
            "nvme",
            "nvme0n1p2",
            "nvme0n/1",
            "nvme0n",
            "nvme../n1",
        ] {
            assert!(controller(wrong).is_none());
        }
    }
    #[test]
    fn smart_log_offsets_and_units() {
        let mut b = [0; 512];
        b[1..3].copy_from_slice(&315u16.to_le_bytes());
        b[32] = 2;
        b[48] = 10;
        b[112] = 9;
        b[128] = 12;
        b[144] = 1;
        b[160] = 3;
        let s = parse(&b);
        assert_eq!(s.temperature, Some(42));
        assert_eq!((s.bytes_read, s.bytes_written), (1_024_000, 5_120_000));
        assert_eq!(
            (s.power_cycles, s.hours, s.unsafe_shutdowns, s.media_errors),
            (9, 12, 1, 3)
        );
    }
}

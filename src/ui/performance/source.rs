use super::*;
use linux::{Battery, Disk, Gpu, Memory, Nic};

pub(super) enum Source<'a> {
    Cpu(&'a System),
    Memory(&'a Memory),
    Disk(&'a Disk),
    Network(&'a Nic),
    Gpu(&'a Gpu),
    Battery(&'a Battery),
}

impl<'a> Source<'a> {
    pub fn lookup(device: &Device, s: &'a System) -> Option<Self> {
        Some(match device {
            Device::Cpu => Self::Cpu(s),
            Device::Memory => Self::Memory(&s.memory),
            Device::Disk(id) => Self::Disk(s.disks.iter().find(|d| d.name == *id)?),
            Device::Network(id) => Self::Network(s.net.iter().find(|n| n.name == *id)?),
            Device::Gpu(id) => Self::Gpu(s.gpus.iter().find(|g| g.name == *id)?),
            Device::Battery(id) => Self::Battery(s.batteries.iter().find(|b| b.name == *id)?),
        })
    }
}

pub(super) type Stats = Vec<(&'static str, String)>;

pub(super) fn or_na(s: &str) -> String {
    if s.is_empty() { NA.into() } else { s.into() }
}

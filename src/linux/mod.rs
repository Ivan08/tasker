//! Direct, read-only kernel sampling. Mutating operations live in actions.
mod drm;
mod gpu;
mod handles;
mod machine;
mod nvidia;
pub use gpu::{Gpu, GpuUsage};
mod process;
mod smart;
mod sockets;
pub use smart::{Smart, read_smart};
pub mod actions;

use std::fs;
mod sampler;
mod snapshot;
pub use sampler::Sampler;
pub use snapshot::{SamplePlan, Snapshot};

pub use machine::{Battery, CoreKind, Cpu, Device, Disk, Host, Memory, Nic, System};
pub use process::{Identity, Inspect, Process, ProcessKey, Resources, State, inspect};
pub use sockets::{Connection, Protocol, SocketId, SocketState};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Services,
    Processes,
    Performance,
    Connections,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rates {
    pub input: f64,
    pub output: f64,
}

impl Rates {
    pub fn total(self) -> f64 {
        self.input + self.output
    }
    fn between(current: [u64; 2], previous: [u64; 2], dt: f64) -> Self {
        Self {
            input: rate(current[0], previous[0], dt),
            output: rate(current[1], previous[1], dt),
        }
    }
}

impl std::ops::AddAssign for Rates {
    fn add_assign(&mut self, rhs: Self) {
        self.input += rhs.input;
        self.output += rhs.output;
    }
}

fn rate(value: u64, old: u64, dt: f64) -> f64 {
    if dt > 0.0 {
        value.saturating_sub(old) as f64 / dt
    } else {
        0.0
    }
}

fn read_trim(path: impl AsRef<std::path::Path>) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn number(path: impl AsRef<std::path::Path>) -> Option<u64> {
    // These are single numeric sysfs attributes. Read them in one syscall
    // without allocating a page based on the virtual file's st_size.
    use std::io::Read;
    let mut buf = [0; 64];
    let len = fs::File::open(path).ok()?.read(&mut buf).ok()?;
    std::str::from_utf8(&buf[..len]).ok()?.trim().parse().ok()
}

fn entries(path: impl AsRef<std::path::Path>) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(path).into_iter().flatten().flatten()
}

pub fn current_uid() -> u32 {
    // SAFETY: geteuid has no arguments.
    unsafe { libc::geteuid() }
}

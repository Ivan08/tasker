use crate::linux::{Device, Page, ProcessKey, Snapshot};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

mod process;
mod record;
mod sensors;

use process::Recent;
pub use sensors::Sensor;

pub const WINDOW: Duration = Duration::from_secs(60);
// Timestamps precede the /proc and driver reads. Keep enough history for
// the longest interval, a short delivery delay and one predecessor.
pub const DISPLAY_RESERVE: Duration = Duration::from_millis(100);
const RETAIN: Duration = Duration::from_secs(65).saturating_add(DISPLAY_RESERVE);

/// Curves use monotonic sampling times, including manual refreshes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Series {
    Cpu,
    Kernel,
    Core(u32),
    CoreKernel(u32),
    Memory,
    Swap,
    Disk,
    Network,
    TaskCpu,
    TaskRam,
    TaskRead,
    TaskWrite,
    TaskRx,
    TaskTx,
    TaskGpu,
    TaskVram,
}
const TASK_SERIES: [Series; 8] = [
    Series::TaskCpu,
    Series::TaskRam,
    Series::TaskRead,
    Series::TaskWrite,
    Series::TaskRx,
    Series::TaskTx,
    Series::TaskGpu,
    Series::TaskVram,
];
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub at: Instant,
    pub value: f64,
    pub break_before: bool,
}

#[derive(Default)]
pub struct History {
    recent: Recent,
    pub lines: HashMap<Series, VecDeque<Point>>,
    pub devices: HashMap<Device, VecDeque<Point>>,
    pub sensors: HashMap<Device, BTreeMap<Sensor, VecDeque<Point>>>,
    pub tracks: HashMap<Device, [VecDeque<Point>; 2]>,
    pub selected: Device,
    pub process: Option<ProcessKey>,
    pub latest: Option<Instant>,
}

fn push(line: &mut VecDeque<Point>, at: Instant, value: f64) {
    if !value.is_finite() {
        return;
    }
    // Interpolate across a short missed reading, without inserting fake zeros.
    // Keep discontinuities for long pauses. Normal intervals are 0.5 to 5 s.
    let mut break_before = false;
    if let Some(last) = line.back() {
        if at < last.at {
            return;
        }
        let age = at.saturating_duration_since(last.at);
        if age < Duration::from_millis(100) {
            break_before = last.break_before;
            line.pop_back();
        } else {
            break_before = age > Duration::from_secs(6);
        }
    }
    line.push_back(Point {
        at,
        value,
        break_before,
    });
    trim(line, at);
}
fn trim(line: &mut VecDeque<Point>, at: Instant) {
    while line
        .get(1)
        .or_else(|| line.front())
        .is_some_and(|p| at.saturating_duration_since(p.at) > RETAIN)
        || line
            .front()
            .is_some_and(|p| at.saturating_duration_since(p.at) > RETAIN + Duration::from_secs(6))
        || line.len() > 660
    {
        line.pop_front();
    }
}

impl History {
    fn device(&mut self, key: Device, at: Instant, value: f64) {
        push(self.devices.entry(key).or_default(), at, value);
    }

    pub fn line(&self, series: Series) -> Option<&VecDeque<Point>> {
        self.lines.get(&series)
    }
    pub fn set_device(&mut self, selected: Device) {
        self.selected = selected;
    }
}
#[cfg(test)]
mod tests;

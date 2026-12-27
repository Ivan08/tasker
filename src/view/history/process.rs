use super::*;
use crate::linux::Resources;
// A small pre-roll for selection, using only values the process table
// has already measured. Never start a global TCP dump for this cache.
struct TaskRecord {
    key: ProcessKey,
    values: [f32; 8],
}
fn values(usage: Resources) -> [f64; 8] {
    [
        usage.cpu,
        usage.rss as f64,
        usage.io.map_or(f64::NAN, |r| r.input),
        usage.io.map_or(f64::NAN, |r| r.output),
        usage.tcp.map_or(f64::NAN, |r| r.input),
        usage.tcp.map_or(f64::NAN, |r| r.output),
        usage.gpu.unwrap_or(f64::NAN),
        usage.gpu_memory.map_or(f64::NAN, |v| v as f64),
    ]
}

#[derive(Default)]
pub(super) struct Recent {
    frames: VecDeque<(Instant, Box<[TaskRecord]>)>,
    records: usize,
}
impl Recent {
    pub(super) fn record(&mut self, snap: &Snapshot) {
        const LIMIT: usize = (768 * 1024) / size_of::<TaskRecord>();
        let at = snap.at;
        if snap.page == Page::Processes
            && !snap.processes.is_empty()
            && snap.processes.len() <= LIMIT
            && self
                .frames
                .back()
                .is_none_or(|(t, _)| at.saturating_duration_since(*t) >= Duration::from_millis(330))
        {
            let frame: Box<[_]> = snap
                .processes
                .iter()
                .filter(|p| !p.identity.kernel)
                .map(|p| TaskRecord {
                    key: p.key,
                    values: values(p.usage).map(|v| v as f32),
                })
                .collect();
            self.records += frame.len();
            self.frames.push_back((at, frame));
        }
        while self.records > LIMIT
            || self
                .frames
                .front()
                .is_some_and(|(t, _)| at.saturating_duration_since(*t) > RETAIN)
        {
            if let Some((_, frame)) = self.frames.pop_front() {
                self.records -= frame.len()
            }
        }
    }
}

impl History {
    pub fn set_process(&mut self, key: Option<ProcessKey>) {
        if self.process != key {
            self.process = key;
            for series in TASK_SERIES {
                self.lines.remove(&series);
            }
            if let Some(key) = key {
                for (at, frame) in &self.recent.frames {
                    if let Ok(i) = frame.binary_search_by_key(&key, |p| p.key) {
                        for (series, value) in TASK_SERIES.into_iter().zip(frame[i].values) {
                            if value.is_finite() {
                                push(self.lines.entry(series).or_default(), *at, value as f64)
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn record_process(&mut self, snap: &Snapshot) {
        let Some(p) = self.process.and_then(|key| snap.process(key)) else {
            return;
        };
        for (series, value) in TASK_SERIES.into_iter().zip(values(p.usage)) {
            if value.is_finite() {
                push(self.lines.entry(series).or_default(), snap.at, value)
            }
        }
    }
}

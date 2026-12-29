use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(5);

/// The moment of one sample on both host clocks.
#[derive(Clone, Copy)]
pub(super) struct Moment {
    pub wall: u64,
    pub at: Instant,
}

struct Seen {
    stamp: u64,
    changed: Option<Instant>,
}

/// Driver timestamps come from a clock that drifts away from the host by
/// minutes over days of uptime. Judge a block by whether its timestamp keeps
/// changing. The wall clock only helps to accept the very first reading.
#[derive(Default)]
pub(super) struct Freshness(RefCell<BTreeMap<usize, Seen>>);

impl Freshness {
    pub fn check(&self, offset: usize, stamp: u64, now: Moment) -> bool {
        let mut blocks = self.0.borrow_mut();
        let changed = match blocks.get(&offset) {
            Some(seen) if seen.stamp == stamp => seen.changed,
            Some(_) => Some(now.at),
            // A block left by an earlier client may be arbitrarily old. If
            // the clocks disagree, wait until the driver publishes again.
            None => (u128::from(stamp.abs_diff(now.wall)) < LIMIT.as_nanos()).then_some(now.at),
        };
        blocks.insert(offset, Seen { stamp, changed });
        changed.is_some_and(|t| now.at.saturating_duration_since(t) < LIMIT)
    }
}

use super::freshness::{Freshness, Moment};
use std::ptr::NonNull;
use std::sync::atomic::{Ordering, fence};
pub(super) const SEQ_START: u64 = 0xff00_0000_0000_0000;
/// Only read the integer fields needed for one metric, never form a Rust
/// reference to memory being updated by the driver.
pub(super) struct Region<'a> {
    pub ptr: NonNull<u8>,
    pub len: usize,
    pub now: Moment,
    pub freshness: &'a Freshness,
}

/// Odd sequence numbers and zero mark a block that is not ready to be read.
pub(super) fn published(stamp: u64) -> bool {
    stamp != 0 && (stamp < SEQ_START || stamp & 1 == 0)
}

impl Region<'_> {
    pub fn fresh(&self, offset: usize, stamp: u64) -> bool {
        self.freshness.check(offset, stamp, self.now)
    }

    pub fn block<const N: usize>(&self, offset: usize) -> Option<[u32; N]> {
        self.stamped_block(offset).map(|(_, words)| words)
    }

    pub fn stamped_block<const N: usize>(&self, offset: usize) -> Option<(u64, [u32; N])> {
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
                if !published(stamp) {
                    continue;
                }
                fence(Ordering::Acquire);
                let data = p.add(8).cast::<[u32; N]>().read_volatile();
                fence(Ordering::Acquire);
                if stamp == p.cast::<u64>().read_volatile() {
                    return (stamp >= SEQ_START || self.fresh(offset, stamp))
                        .then_some((stamp, data));
                }
            }
        }
        None
    }

    pub fn legacy_memory(&self) -> Option<(u64, u64)> {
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
}
pub(super) fn wide(a: u32, b: u32) -> u64 {
    u64::from(a) | (u64::from(b) << 32)
}

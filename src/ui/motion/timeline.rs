use super::*;

#[derive(Clone, Copy)]
pub(super) struct Timeline {
    pub(super) origin: Instant,
    pub(super) sample: Instant,
    pub(super) end: Instant,
    pub(super) rate: f64,
}

impl Timeline {
    pub(super) fn new(
        previous: Option<Self>,
        sample: Instant,
        interval: u64,
        now: Instant,
    ) -> Self {
        let target = sample + Duration::from_millis(interval) + DISPLAY_RESERVE;
        let mut timeline = Self {
            origin: sample,
            sample,
            end: target,
            rate: 1.,
        };
        if let Some(prev) = previous {
            if sample == prev.sample {
                // Pointer moves and full repaints do not restart the clock.
                return prev;
            }
            timeline.origin = prev.origin;
            if let Some(delta) = sample.checked_duration_since(prev.sample)
                && delta <= Duration::from_secs(6)
                && target > now
            {
                // Keep the playhead continuous across interval changes or an
                // unusually late delivery. Catch up at no more than 2x speed.
                let pending = delta + prev.remaining(now);
                let budget = (target - now).max(pending / 2);
                timeline.rate = pending.as_secs_f64() / budget.as_secs_f64();
                timeline.end = now + budget;
            }
        }
        timeline
    }

    pub(super) fn remaining(self, now: Instant) -> Duration {
        self.end.saturating_duration_since(now).mul_f64(self.rate)
    }

    fn period(fps: u32) -> u32 {
        // Every smaller chart can share one out of N large-chart ticks.
        (1_000_000_000 / 60) * (60 / fps)
    }

    pub(super) fn tick(self, now: Instant, fps: u32) -> u128 {
        now.saturating_duration_since(self.origin).as_nanos() / Self::period(fps) as u128
    }

    pub(super) fn deadline(self, now: Instant, fps: u32) -> Instant {
        // Keep the cadence independent of scheduler and painting latency.
        // A late frame skips ahead rather than accumulating a backlog.
        let period = Self::period(fps);
        let elapsed = now.saturating_duration_since(self.origin).as_nanos();
        let wait = period - (elapsed % period as u128) as u32;
        let wait = if wait < period / 4 {
            wait + period
        } else {
            wait
        };
        (now + Duration::from_nanos(wait as u64)).min(self.end)
    }
}

/// Positions in 1/256 physical pixels in the cached raster.
#[derive(Clone, Copy, Default)]
pub(in crate::ui) struct Travel {
    pub(super) end: usize,
    pub(super) span: Duration,
    pub(super) units_per_second: f64,
    pub(super) fps: u32,
}

impl Travel {
    pub fn extra(self) -> usize {
        self.end.div_ceil(UNIT)
    }

    pub fn tip(self) -> f32 {
        self.end as f32 / UNIT as f32
    }

    pub(super) fn offset(self, remaining: Duration) -> usize {
        self.end - (self.span.min(remaining).as_secs_f64() * self.units_per_second).round() as usize
    }
}

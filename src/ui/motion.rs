//! Reveal the most recent measured interval from right to left. All plots
//! in a frame share a clock, including the small device and process plots.
//! Only the cached curves move. Labels keep showing the latest measurement.
use super::*;

mod strip;
pub(super) use strip::Strip;

const UNIT: usize = 256;

#[derive(Default)]
pub(super) struct Motion {
    strips: Vec<Strip>,
    at: Option<Instant>,
    timeline: Option<Timeline>,
    next: Option<Instant>,
}

#[derive(Clone, Copy)]
struct Timeline {
    origin: Instant,
    sample: Instant,
    end: Instant,
    rate: f64,
}

impl Timeline {
    fn new(previous: Option<Self>, sample: Instant, interval: u64, now: Instant) -> Self {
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

    fn remaining(self, now: Instant) -> Duration {
        self.end.saturating_duration_since(now).mul_f64(self.rate)
    }

    fn period(fps: u32) -> u32 {
        // Every smaller chart can share one out of N large-chart ticks.
        (1_000_000_000 / 60) * (60 / fps)
    }

    fn tick(self, now: Instant, fps: u32) -> u128 {
        now.saturating_duration_since(self.origin).as_nanos() / Self::period(fps) as u128
    }

    fn deadline(self, now: Instant, fps: u32) -> Instant {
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
pub(super) struct Travel {
    end: usize,
    span: Duration,
    units_per_second: f64,
    fps: u32,
}

impl Travel {
    pub fn extra(self) -> usize {
        self.end.div_ceil(UNIT)
    }

    pub fn tip(self) -> f32 {
        self.end as f32 / UNIT as f32
    }

    fn offset(self, remaining: Duration) -> usize {
        self.end - (self.span.min(remaining).as_secs_f64() * self.units_per_second).round() as usize
    }
}

impl Motion {
    pub fn start(&mut self, sample: Option<Instant>, interval: u64) {
        self.start_at(sample, interval, Instant::now());
    }

    fn start_at(&mut self, sample: Option<Instant>, interval: u64, at: Instant) {
        // An empty/constant plot did not display a moving playhead. Do
        // not catch up from a hidden view or an isolated startup sample.
        if self.at.is_some() && self.strips.is_empty() {
            self.timeline = None;
        }
        self.strips.clear();
        self.next = None;
        self.at = sample.map(|_| at);
        if let Some(sample) = sample {
            self.timeline = Some(Timeline::new(self.timeline, sample, interval, at));
        }
    }

    pub fn travel(&self, speed: f64, span: Duration) -> Travel {
        let Some((frame, _)) = self.timeline.zip(self.at) else {
            return Travel::default();
        };
        // A newly selected process can have less than one interval of history.
        let span = frame.remaining(frame.sample).min(span);
        let units_per_second = speed * UNIT as f64;
        let distance = (span.as_secs_f64() * units_per_second).round() as usize;
        if distance == 0 {
            return Travel::default();
        }
        // Keep old samples on the same subpixel grid when a fresh reading
        // rebuilds the raster. Otherwise the entire history shimmers at once.
        let elapsed = frame
            .sample
            .saturating_duration_since(frame.origin)
            .as_secs_f64();
        let phase = (elapsed * units_per_second).round() as usize % UNIT;
        Travel {
            end: distance.next_multiple_of(UNIT) + phase,
            span,
            units_per_second,
            fps: if speed >= 12. {
                60
            } else if speed >= 4. {
                30
            } else {
                15
            },
        }
    }

    pub fn shift(&self, r: Rect) -> f32 {
        self.strips
            .last()
            .filter(|s| s.matches(r))
            .map_or(0., |s| (s.travel.end - s.offset) as f32 / UNIT as f32)
    }

    pub fn protect(&mut self, r: Rect) {
        self.strips.retain_mut(|s| s.protect(r));
        if self.strips.is_empty() {
            self.next = None;
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.next
    }

    pub fn add(&mut self, mut strip: Strip, raster: &[u8], buffer: &mut [u8], stride: usize) {
        let remaining = self
            .timeline
            .zip(self.at)
            .map_or(Duration::ZERO, |(frame, at)| frame.remaining(at));
        strip.offset = strip.travel.offset(remaining);
        strip.synced = [strip.offset; 2];
        if strip.paint(raster, buffer, stride)
            && let Some((frame, at)) = self.timeline.zip(self.at)
            && strip.offset < strip.travel.end
        {
            let begin = frame.end - strip.travel.span.div_f64(frame.rate);
            let next = frame.deadline(at.max(begin), strip.travel.fps);
            self.next = Some(self.next.map_or(next, |old| old.min(next)));
            self.strips.push(strip);
        }
    }

    pub fn finish_frame(&mut self, buffer: &mut [u8], width: u32, now: Instant) {
        // A full layout can take longer than a tick. Bring the curves up
        // to presentation time before the compositor sees the new frame.
        if self
            .next
            .is_some_and(|due| due <= now + Duration::from_millis(3))
        {
            self.scroll(buffer, width, now, 0);
            for s in &mut self.strips {
                // Both Wayland slots will be seeded from this same frame.
                s.synced = [s.offset; 2];
            }
        }
    }

    pub fn scroll(
        &mut self,
        buffer: &mut [u8],
        width: u32,
        now: Instant,
        slot: usize,
    ) -> Vec<Rect> {
        self.next = None;
        let Some((frame, at)) = self.timeline.zip(self.at) else {
            return vec![];
        };
        let remaining = frame.remaining(now);
        let mut damage = Vec::with_capacity(self.strips.len());
        let fastest = self.strips.iter().map(|s| s.travel.fps).max().unwrap_or(0);
        let mut fps = 0;
        for strip in &mut self.strips {
            let rate = strip.travel.fps;
            let due = rate == fastest
                || remaining.is_zero()
                || frame.tick(now, rate) != frame.tick(at, rate);
            let next = if due {
                strip.travel.offset(remaining).max(strip.offset)
            } else {
                strip.offset
            };
            if next != strip.offset {
                damage.push(strip.damage);
                strip.offset = next;
            }
            // Wayland may alternate two buffers or reuse the same one.
            if next != strip.synced[slot] {
                strip.update(buffer, width as usize * 4, strip.synced[slot]);
                strip.synced[slot] = next;
            }
            if next < strip.travel.end {
                fps = fps.max(strip.travel.fps);
            }
        }
        if fps > 0 {
            self.at = Some(now);
            self.next = Some(frame.deadline(now, fps));
        }
        damage
    }
}

impl Canvas<'_> {
    /// Put the marker into the raster so it follows its sample under the tooltip.
    pub(super) fn marker(&mut self, area: Rect, x: i32, y: i32, color: Color) {
        let r = self.physical(area);
        let ring = self.t.surface;
        if let Some(s) = self.motion.strips.last_mut().filter(|s| s.matches(r)) {
            let x = (x as f32 * self.scale + s.offset as f32 / UNIT as f32).round() as i32 - s.r.x;
            let y = (y as f32 * self.scale).round() as i32 - s.r.y;
            let mut layer = Canvas::new(
                &mut self.plot_raster,
                s.r.w as u32 + s.travel.extra() as u32,
                s.r.h as u32,
                1.,
                self.fonts,
                self.t,
            );
            layer.dot(x, y, 5. * self.scale, ring);
            layer.dot(x, y, 3.8 * self.scale, color);
            let stride = self.pix.width() as usize * 4;
            s.paint(&self.plot_raster, self.pix.data_mut(), stride);
        } else {
            self.dot(x, y, 5., ring);
            self.dot(x, y, 3.8, color);
        }
    }
}

#[cfg(test)]
mod tests;

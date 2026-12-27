//! One bounded sampling request and one result. A byte on a local socket
//! wakes the display loop, so an idle/paused window never polls on a timer.
use crate::ui::App;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::time::{Duration, Instant};
use tasker::linux::{SamplePlan, Snapshot};
mod worker;
use worker::{Job, Reply, Worker};

pub struct Runtime {
    pub app: App,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub visible: bool,
    worker: Worker,
    suspended: bool,
    busy: bool,
    next: Instant,
    warmup: bool,
    manual: bool,
}

impl Runtime {
    pub fn new(app: App) -> io::Result<Self> {
        let mut rt = Self {
            app,
            worker: Worker::start()?,
            suspended: false,
            busy: false,
            next: Instant::now(),
            warmup: true,
            manual: false,
            width: crate::ui::START_WIDTH as u32,
            height: crate::ui::START_HEIGHT as u32,
            scale: 1.,
            visible: true,
        };
        rt.tick()?;
        Ok(rt)
    }

    pub fn pointer(&mut self, x: f64, y: f64) {
        let scale = self.app.logical_scale(self.width, self.height, self.scale) as f64;
        self.app
            .motion((x / scale).floor() as i32, (y / scale).floor() as i32);
    }

    pub fn set_visible(&mut self, visible: bool) {
        if visible && !self.visible {
            self.app.dirty = true;
            if !self.app.paused {
                self.app.refresh = true
            }
        }
        self.visible = visible;
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: f32) {
        if self.width != width || self.height != height || self.scale != scale {
            self.app.dirty = true;
            self.width = width;
            self.height = height;
            self.scale = scale;
        }
    }

    pub fn tick(&mut self) -> io::Result<()> {
        let now = Instant::now();
        self.app.tick(now);
        if self.busy {
            let Some(reply) = self.worker.receive()? else {
                return Ok(());
            };
            self.busy = false;
            match reply {
                Reply::Frame(result, plan) => self.frame(result, plan),
                Reply::Done(id, outcome) => self.app.completed(id, outcome),
            }
        }
        self.schedule(now)
    }

    fn frame(&mut self, result: io::Result<Box<Snapshot>>, plan: SamplePlan) {
        match result {
            Ok(snap) if !self.app.paused || self.manual || self.warmup => {
                if snap.page != self.app.page || plan.history_only && !self.visible {
                    self.app.record_background(&snap)
                } else if plan.history_only {
                    self.app.record_focused(&snap, plan.selected)
                } else {
                    self.app.accept(*snap)
                }
            }
            Ok(_) => {}
            Err(e) => self.app.sample_failed(e.to_string()),
        }
        self.warmup = false;
    }

    fn schedule(&mut self, now: Instant) -> io::Result<()> {
        if let Some((id, work)) = self.app.pending.take() {
            self.worker.send(Job::Work(id, work))?;
            self.busy = true;
        } else if self.app.refresh || (!self.app.paused && now >= self.next) {
            self.worker
                .send(Job::Sample(self.app.plan(!self.visible)))?;
            self.suspended = false;
            self.busy = true;
            self.manual = self.app.refresh;
            self.app.refresh = false;
            let ms = if self.warmup {
                280
            } else if !self.visible {
                self.app.interval.max(1000)
            } else {
                self.app.interval
            };
            self.next = now + Duration::from_millis(ms);
        } else if !self.suspended && self.app.paused {
            self.worker.send(Job::Suspend)?;
            self.suspended = true;
        }
        Ok(())
    }

    pub fn motion_deadline(&self) -> Option<Instant> {
        if self.visible && !self.app.needs_paint() && !self.app.paused {
            self.app.animation_deadline()
        } else {
            None
        }
    }
    pub fn should_draw(&self) -> bool {
        self.visible
            && (self.app.needs_paint()
                || self.motion_deadline().is_some_and(|t| t <= Instant::now()))
    }

    /// Collect early buffer notifications on the next animation tick. Only
    /// batch when that tick is within one 60 Hz frame. Sampling, work replies
    /// and UI deadlines still interrupt the wait. Longer waits poll input.
    pub fn wait_for_frame(&self) -> io::Result<bool> {
        let Some(next) = self.motion_deadline() else {
            return Ok(false);
        };
        let now = Instant::now();
        if next <= now || next - now > Duration::from_millis(17) {
            return Ok(false);
        }
        self.wait(-1, Some(next), false, None)?;
        Ok(true)
    }

    pub fn paint(&mut self, buf: &mut [u8]) {
        self.app.paint(buf, self.width, self.height, self.scale);
    }

    pub fn wait(
        &self,
        display: RawFd,
        extra: Option<Instant>,
        write: bool,
        paste: Option<RawFd>,
    ) -> io::Result<i16> {
        let sample = (!self.busy && !self.app.paused).then_some(self.next);
        let deadline = sample
            .into_iter()
            .chain(self.app.deadline())
            .chain(extra)
            .min();
        let ms = deadline.map_or(-1, |t| {
            let duration = t.saturating_duration_since(Instant::now());
            duration.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32
        });

        let events = libc::POLLIN | if write { libc::POLLOUT } else { 0 };
        let mut fds = [
            poll_fd(display, events),
            poll_fd(self.worker.wake.as_raw_fd(), libc::POLLIN),
            poll_fd(paste.unwrap_or(-1), libc::POLLIN),
        ];
        // SAFETY: fds contains initialized pollfd structures for the full call.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, ms) } < 0 {
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::Interrupted {
                return Err(err);
            }
        }
        if fds[0].revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
            return Err(io::Error::other("Дисплей отключён"));
        }
        Ok(fds[0].revents)
    }
}

fn poll_fd(fd: RawFd, events: i16) -> libc::pollfd {
    libc::pollfd {
        fd,
        events,
        revents: 0,
    }
}

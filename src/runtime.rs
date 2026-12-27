//! One bounded sampling request and one result. A byte on a local socket
//! wakes the display loop, so an idle/paused window never polls on a timer.
use crate::ui::App;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::time::{Duration, Instant};
use tasker::linux::{SamplePlan, Sampler, Snapshot};

use crate::work::{Outcome, Work};

enum Job {
    Sample(SamplePlan),
    Work(u64, Work),
    Suspend,
}
enum Reply {
    Frame(io::Result<Box<Snapshot>>, bool),
    Done(u64, Outcome),
}

pub struct Runtime {
    pub app: App,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub visible: bool,
    jobs: SyncSender<Job>,
    results: Receiver<Reply>,
    suspended: bool,
    wake: UnixStream,
    busy: bool,
    next: Instant,
    warmup: bool,
    manual: bool,
}

impl Runtime {
    pub fn new(app: App) -> io::Result<Self> {
        let (jobs, rx) = mpsc::sync_channel::<Job>(1);
        let (sender, results) = mpsc::sync_channel(1);
        let (wake, mut tx) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        std::thread::Builder::new()
            .name("tasker-sample".into())
            .spawn(move || {
                let mut sampler = Sampler::default();
                let mut publish =
                    |result| sender.send(result).is_ok() && tx.write_all(&[1]).is_ok();
                while let Ok(job) = rx.recv() {
                    let connected = match job {
                        Job::Sample(plan) => sampler.sample_live(plan, |result| {
                            publish(Reply::Frame(result.map(Box::new), plan.history_only))
                        }),
                        Job::Work(id, work) => publish(Reply::Done(id, work.run())),
                        Job::Suspend => {
                            sampler.suspend();
                            continue;
                        }
                    };
                    if !connected {
                        break;
                    }
                }
            })?;
        let mut rt = Self {
            app,
            jobs,
            results,
            wake,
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
            let mut byte = [0];
            match self.wake.read(&mut byte) {
                Ok(0) => return Err(io::Error::other("Поток сбора данных остановился")),
                Ok(_) => {
                    self.busy = false;
                    match self.results.try_recv() {
                        Ok(Reply::Frame(result, history_only)) => {
                            match result {
                                Ok(snap) if !self.app.paused || self.manual || self.warmup => {
                                    if history_only || snap.page != self.app.page {
                                        self.app.record_background(&snap)
                                    } else {
                                        self.app.accept(*snap)
                                    }
                                }
                                Ok(_) => {}
                                Err(e) => self.app.sample_failed(e.to_string()),
                            }
                            self.warmup = false;
                        }
                        Ok(Reply::Done(id, outcome)) => self.app.completed(id, outcome),
                        Err(TryRecvError::Disconnected) => {
                            return Err(io::Error::other("Поток сбора данных закрыт"));
                        }
                        Err(TryRecvError::Empty) => {}
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e),
            }
        }
        let disconnected = || io::Error::other("Нет связи с потоком сбора");
        if !self.busy
            && let Some((id, work)) = self.app.pending.take()
        {
            self.jobs
                .send(Job::Work(id, work))
                .map_err(|_| disconnected())?;
            self.busy = true;
        } else if !self.busy && (self.app.refresh || (!self.app.paused && now >= self.next)) {
            self.jobs
                .send(Job::Sample(self.app.plan(!self.visible)))
                .map_err(|_| disconnected())?;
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
        } else if !self.busy && !self.suspended && self.app.paused {
            self.jobs.send(Job::Suspend).map_err(|_| disconnected())?;
            self.suspended = true;
        }
        Ok(())
    }

    pub fn motion_deadline(&self) -> Option<Instant> {
        if self.visible && !self.app.dirty && !self.app.paused {
            self.app.animation_deadline()
        } else {
            None
        }
    }
    pub fn should_draw(&self) -> bool {
        self.visible
            && (self.app.dirty || self.motion_deadline().is_some_and(|t| t <= Instant::now()))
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
        let mut fds = [
            libc::pollfd {
                fd: display,
                events: libc::POLLIN | if write { libc::POLLOUT } else { 0 },
                revents: 0,
            },
            libc::pollfd {
                fd: self.wake.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: paste.unwrap_or(-1),
                events: libc::POLLIN,
                revents: 0,
            },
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

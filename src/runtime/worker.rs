use crate::work::{Outcome, Work};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, SyncSender};
use tasker::linux::{SamplePlan, Sampler, Snapshot};

pub(super) enum Job {
    Sample(SamplePlan),
    Work(u64, Work),
    Suspend,
}
pub(super) enum Reply {
    Frame(io::Result<Box<Snapshot>>, bool),
    Done(u64, Outcome),
}

pub(super) struct Worker {
    jobs: SyncSender<Job>,
    results: Receiver<Reply>,
    pub wake: UnixStream,
}

impl Worker {
    pub fn start() -> io::Result<Self> {
        let (jobs, rx) = mpsc::sync_channel::<Job>(1);
        let (sender, results) = mpsc::sync_channel(1);
        let (wake, tx) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        std::thread::Builder::new()
            .name("tasker-sample".into())
            .spawn(move || sample_loop(rx, sender, tx))?;

        Ok(Self {
            jobs,
            results,
            wake,
        })
    }

    pub fn send(&self, job: Job) -> io::Result<()> {
        self.jobs
            .send(job)
            .map_err(|_| io::Error::other("Нет связи с потоком сбора"))
    }

    pub fn receive(&mut self) -> io::Result<Option<Reply>> {
        let mut byte = [0];
        match self.wake.read(&mut byte) {
            Ok(0) => Err(io::Error::other("Поток сбора данных остановился")),
            // The producer queues the reply before writing the wakeup byte.
            Ok(_) => self
                .results
                .try_recv()
                .map(Some)
                .map_err(|_| io::Error::other("Поток сбора данных закрыт")),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}

fn sample_loop(rx: Receiver<Job>, sender: SyncSender<Reply>, mut tx: UnixStream) {
    let mut sampler = Sampler::default();
    let mut publish = |result| sender.send(result).is_ok() && tx.write_all(&[1]).is_ok();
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
}

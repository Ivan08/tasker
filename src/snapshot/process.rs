use std::io::{self, Write};
use tasker::linux::Process;
use tasker::view::{bytes, percent};

pub(super) fn print(stdout: &mut impl Write, processes: &mut [Process]) -> io::Result<()> {
    writeln!(stdout, "{:>8} {:>8} {:>14}    ПРОЦЕСС", "PID", "CPU", "RSS")?;
    processes.sort_unstable_by(|a, b| {
        b.usage
            .cpu
            .total_cmp(&a.usage.cpu)
            .then(b.usage.rss.cmp(&a.usage.rss))
    });
    for p in processes.iter().take(12) {
        writeln!(
            stdout,
            "{:>8} {:>8} {:>14}    {}",
            p.key.pid,
            percent(p.usage.cpu),
            bytes(p.usage.rss),
            name(p)
        )?;
    }
    Ok(())
}

pub(super) fn name(p: &Process) -> String {
    p.identity
        .name
        .chars()
        .filter(|v| !v.is_control())
        .collect()
}

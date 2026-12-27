//! Run with cargo run --release --example sample_cost.
use std::time::{Duration, Instant};
use tasker::linux::{Page, Sampler};
fn main() {
    for (page, net, gpu) in [
        (Page::Processes, false, false),
        (Page::Processes, false, true),
        (Page::Processes, true, true),
        (Page::Performance, false, false),
        (Page::Performance, false, true),
        (Page::Connections, true, false),
    ] {
        let mut sampler = Sampler::default();
        let mut samples = vec![];
        let mut counts = (0, 0, 0);
        let mut warning = None;
        for _ in 0..16 {
            let at = Instant::now();
            let frame = sampler.sample_with_gpu(page, net, gpu).unwrap();
            samples.push(at.elapsed().as_secs_f64() * 1000.);
            counts = (
                frame.processes.len(),
                frame.connections.len(),
                frame
                    .connections
                    .iter()
                    .filter(|c| !c.owners.is_empty())
                    .count(),
            );
            warning = frame.warning;
            std::thread::sleep(Duration::from_millis(20));
        }
        let init = samples.remove(0);
        samples.sort_by(f64::total_cmp);
        println!(
            "{page:?} (net={net}, gpu={gpu}, tasks/sockets/mapped={counts:?}): cold {init:.2} ms, median {:.2} ms, max {:.2} ms, {warning:?}",
            samples[7], samples[14]
        );
    }
}

use super::{
    Gpu,
    region::{Region, SEQ_START, wide},
};
impl Region<'_> {
    pub fn clients(&self, offset: usize, g: &mut Gpu) {
        if let Some((published, data)) = self.stamped_block::<130>(offset) {
            // The driver publishes all five samples together. Its timestamps
            // can lag the host clock by over a second. Expiring individual
            // entries against each UI poll changes the average mid-batch and
            // can drop the PID completely before the next publication.
            let reference = if published < SEQ_START {
                published // already checked for freshness by stamped_block
            } else {
                // Sequence-only blocks carry real timestamps in the samples.
                let Some(newest) = data
                    .as_chunks::<26>()
                    .0
                    .iter()
                    .map(|s| wide(s[0], s[1]))
                    .filter(|&t| t > 0 && t < SEQ_START)
                    .max()
                    .filter(|&t| self.fresh(offset, t))
                else {
                    return;
                };
                newest
            };
            assign_samples(&data, reference, g);
        }
    }
}

pub(super) fn assign_samples(data: &[u32; 130], reference: u64, g: &mut Gpu) {
    // Five samples covering approximately one second. A PID is sampled
    // per engine, so this is a statistical estimate, not exact elapsed time.
    let mut by_engine = std::collections::BTreeMap::<(u32, usize), u32>::new();
    let mut count = 0u32;
    for frame in data.as_chunks::<26>().0 {
        let stamp = wide(frame[0], frame[1]);
        if stamp == 0 || stamp.abs_diff(reference) > 2_000_000_000 {
            continue;
        }
        count += 1;
        // Skip frame-buffer traffic. For each task show the busiest of
        // graphics, video encode/decode, JPEG and optical flow.
        for (engine, &[load, _, pid, _]) in frame[6..].as_chunks::<4>().0.iter().enumerate() {
            if pid == 0 || pid == u32::MAX || load > 10000 {
                continue;
            }
            *by_engine.entry((pid, engine)).or_default() += load;
        }
    }
    for ((pid, _), load) in by_engine {
        let percent = f64::from(load) / f64::from(count * 100);
        let entry = g.clients.entry(pid).or_default();
        entry.busy = Some(percent.max(entry.busy.unwrap_or_default()));
    }
}

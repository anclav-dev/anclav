//! A Direct VPS profile's process watches, as a machine's VMM keeps them: one
//! sampler for all the watches there are (the profile's page and its process
//! window together), reading the views of all of them, its sample given to
//! each; nothing is read without a watch.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{ProcessDetail, ProcessSample};
use anclav_vmm_protocol::ControlResponse;

use crate::direct_proc::DirectProcSampler;

/// How often a sample is sent to each watch.
const PERIOD: Duration = Duration::from_secs(1);
/// A sample this young is given to another watch as it is, not read again.
const FRESH: Duration = Duration::from_millis(900);

#[derive(Default)]
pub(crate) struct Watchers {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    last_id: u64,
    views: Vec<(u64, Vec<ProcessDetail>)>,
    sampler: Option<DirectProcSampler>,
    made: Option<(Instant, ProcessSample)>,
}

impl Watchers {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, details: &[ProcessDetail]) -> u64 {
        let mut all = self.inner();
        all.last_id += 1;
        let id = all.last_id;
        all.views.push((id, details.to_vec()));
        id
    }

    /// The last watch gone: the sampler and what it kept go with it.
    fn remove(&self, id: u64) {
        let mut all = self.inner();
        all.views.retain(|(i, _)| *i != id);
        if all.views.is_empty() {
            all.sampler = None;
            all.made = None;
        }
    }

    /// The newest sample, read anew unless one is fresh, with the views of
    /// every watch; `None` while the sampler only starts counting.
    fn sample(&self) -> Option<ProcessSample> {
        let mut all = self.inner();
        if let Some((at, s)) = &all.made
            && at.elapsed() < FRESH
        {
            return Some(s.clone());
        }
        let views = ProcessDetail::union(all.views.iter().flat_map(|(_, v)| v.iter().copied()));
        let sampler = all.sampler.get_or_insert_with(|| DirectProcSampler::new(&views));
        sampler.set_details(&views);
        let made = sampler.next_sample();
        all.made = made.clone().map(|s| (Instant::now(), s));
        made
    }
}

/// Serves one watching connection until its client goes or the daemon stops.
pub(crate) fn stream(
    writer: &mut impl Write,
    stop: &AtomicBool,
    details: &[ProcessDetail],
    watchers: &Watchers,
) {
    let id = watchers.add(details);
    let _ = watchers.sample();
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(PERIOD);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if let Some(sample) = watchers.sample()
            && crate::direct_daemon::write_resp(writer, &ControlResponse::Processes { sample }).is_err()
        {
            break;
        }
    }
    watchers.remove(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_watches_share_one_sampler_with_both_views_and_it_goes_with_the_last() {
        let w = Watchers::default();
        let a = w.add(&[ProcessDetail::Cpu]);
        let b = w.add(&[ProcessDetail::Disk]);
        let _ = w.sample();
        assert!(w.inner().sampler.is_some());
        w.remove(a);
        assert!(w.inner().sampler.is_some(), "one watch is left");
        w.remove(b);
        assert!(w.inner().sampler.is_none() && w.inner().made.is_none());
    }
}

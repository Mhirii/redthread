//! Requests that are slow again and again, with the same time between. A scheduled job does that.

use redthread_core::{Clue, Confidence, Millis, Percentile, Seen, TimeWindow, Timestamp};

use crate::limits::{
    SPIKE_GAP, SPIKE_LONGEST, SPIKE_OFF, SPIKE_SAMPLES, SPIKE_SHARE, SPIKE_SLOWER, SPIKE_TIMES,
    SPIKE_WAVES, SPIKES, SPIKES_SURE,
};
use crate::run::BUCKET;
use crate::series::{Bucket, Times};

/// All requests of a level, by buckets.
pub(crate) struct Rhythm {
    start: Timestamp,
    /// How many there are in each, and how many of them are slow. `None` when it is left out.
    buckets: Vec<Option<(u64, u64)>>,
}

impl Rhythm {
    /// `counts` says for each bucket whether it isn't left out.
    pub(crate) fn new(start: Timestamp, counts: impl Iterator<Item = bool>) -> Self {
        Self {
            start,
            buckets: counts.map(|counts| counts.then_some((0, 0))).collect(),
        }
    }

    /// One request. Each is slow by its own median.
    pub(crate) fn add(&mut self, buckets: &[Option<&Bucket>]) {
        let times = Times::of(buckets.iter().flatten().map(|one| &one.all));
        if times.samples == 0 {
            return;
        }
        let median = times.percentile(Percentile::P50);
        let slow = (median * SPIKE_TIMES).max(median + SPIKE_SLOWER);
        for (sum, bucket) in self.buckets.iter_mut().zip(buckets) {
            let (Some(sum), Some(bucket)) = (sum, bucket) else {
                continue;
            };
            for &(elapsed, samples) in &bucket.all {
                sum.0 += samples;
                if elapsed as f64 >= slow {
                    sum.1 += samples;
                }
            }
        }
    }

    /// Where each spike begins and how many buckets it lasts.
    fn spikes(&self) -> Vec<(usize, usize)> {
        let is_slow = |bucket: &Option<(u64, u64)>| {
            bucket.is_some_and(|(samples, slow)| {
                samples >= SPIKE_SAMPLES && slow as f64 >= samples as f64 * SPIKE_SHARE
            })
        };
        let mut spikes: Vec<(usize, usize)> = Vec::new();
        for (at, _) in self
            .buckets
            .iter()
            .enumerate()
            .filter(|(_, one)| is_slow(one))
        {
            match spikes.last_mut() {
                Some((start, length)) if *start + *length == at => *length += 1,
                _ => spikes.push((at, 1)),
            }
        }
        spikes.retain(|(_, length)| *length <= SPIKE_LONGEST);
        spikes
    }

    /// The test sends in waves, so the spikes are its own. Their beginning alone tells it too,
    /// because fewer requests start while the users wait.
    fn is_wave(&self, spikes: &[(usize, usize)]) -> bool {
        let average = |wanted: &dyn Fn(usize) -> bool| {
            let some = self.buckets.iter().enumerate();
            let some = some.filter(|(at, _)| wanted(*at));
            let some: Vec<u64> = some.filter_map(|(_, one)| Some((*one)?.0)).collect();
            some.iter().sum::<u64>() as f64 / some.len().max(1) as f64
        };
        let is_inside = |at: usize| {
            let mut spikes = spikes.iter();
            spikes.any(|&(start, length)| (start..start + length).contains(&at))
        };
        let is_first = |at: usize| spikes.iter().any(|&(start, _)| start == at);
        let between = average(&|at| !is_inside(at)) * SPIKE_WAVES;
        average(&is_inside) >= between || average(&is_first) >= between
    }

    pub(crate) fn clue(&self) -> Option<Clue> {
        let spikes = self.spikes();
        if spikes.len() < SPIKES || self.is_wave(&spikes) {
            return None;
        }
        let gaps = spikes.windows(2).map(|pair| pair[1].0 - pair[0].0);
        let mut gaps: Vec<usize> = gaps.collect();
        gaps.sort_unstable();
        let (shortest, middle, longest) = (gaps[0], gaps[gaps.len() / 2], gaps[gaps.len() - 1]);
        let off = (middle as f64 * SPIKE_OFF).max(1.0);
        let is_regular = (middle - shortest).max(longest - middle) as f64 <= off;
        if !is_regular || shortest < SPIKE_GAP {
            return None;
        }
        let millis = |buckets: usize| Millis(buckets as u64 * BUCKET as u64);
        let first = self.start.as_millis() + spikes[0].0 as i64 * BUCKET;
        let (last, length) = spikes[spikes.len() - 1];
        let end = self.start.as_millis() + (last + length) as i64 * BUCKET;
        Some(Clue {
            window: TimeWindow::new(Timestamp::from_millis(first), Timestamp::from_millis(end))
                .ok(),
            seen: Seen::Rhythm {
                shortest: millis(shortest),
                longest: millis(longest),
                times: spikes.len() as u64,
                first: Timestamp::from_millis(first),
            },
            confidence: if spikes.len() >= SPIKES_SURE {
                Confidence::High
            } else {
                Confidence::Medium
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten minutes with a spike in each. Between them, 100 requests start in every bucket.
    fn spikes_of(spike: &[u64], left_out: usize) -> Option<Clue> {
        let buckets = (0..60).map(|at| {
            let bucket = spike.get(at % 6).map_or((100, 0), |&slow| (slow, slow));
            (at >= left_out).then_some(bucket)
        });
        let rhythm = Rhythm {
            start: Timestamp::from_millis(0),
            buckets: buckets.collect(),
        };
        rhythm.clue()
    }

    #[test]
    fn a_test_that_sends_in_waves_makes_the_spikes_itself() {
        assert!(spikes_of(&[80], 0).is_some());
        assert_eq!(spikes_of(&[130], 0), None);
        assert_eq!(spikes_of(&[200, 40, 40], 0), None);
    }

    #[test]
    fn time_that_is_left_out_is_no_time_without_requests() {
        assert!(spikes_of(&[100], 24).is_some());
    }
}

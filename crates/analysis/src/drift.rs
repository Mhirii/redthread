//! Requests that get slower and slower on a level, without any moment where it broke.

use redthread_core::{Clue, Confidence, Millis, Percentile, SampleOf, Seen, TimeWindow};

use crate::limits::{
    DRIFT_LENGTH, DRIFT_PARTS, DRIFT_SAMPLES, DRIFT_SLOWER, DRIFT_STEP, DRIFT_SURE, DRIFT_TIMES,
    DRIFT_UP,
};
use crate::series::{Bucket, Times};

pub(crate) struct Drift {
    window: TimeWindow,
    buckets: usize,
    /// With the medians of the first and the last part.
    rising: Vec<(SampleOf, f64, f64)>,
}

impl Drift {
    pub(crate) fn new(window: TimeWindow) -> Self {
        Self {
            window,
            buckets: 0,
            rising: Vec::new(),
        }
    }

    pub(crate) fn add(&mut self, of: &SampleOf, buckets: &[&Bucket]) {
        self.buckets = buckets.len();
        if buckets.len() < DRIFT_LENGTH {
            return;
        }
        let parts = (0..DRIFT_PARTS).map(|part| {
            let edge = |part: usize| part * buckets.len() / DRIFT_PARTS;
            let part = &buckets[edge(part)..edge(part + 1)];
            let times = Times::of(part.iter().map(|one| &one.all));
            (times.samples >= DRIFT_SAMPLES).then(|| times.percentile(Percentile::P50))
        });
        let Some(medians) = parts.collect::<Option<Vec<f64>>>() else {
            return;
        };
        if let Some((from, to)) = rise(&medians) {
            self.rising.push((of.clone(), from, to));
        }
    }

    pub(crate) fn clue(self) -> Option<Clue> {
        let others = (self.rising.len() as u64).saturating_sub(1);
        let rises = |one: &(SampleOf, f64, f64)| one.2 - one.1;
        let most = self.rising.into_iter();
        let (of, from, to) = most.max_by(|one, other| rises(one).total_cmp(&rises(other)))?;
        Some(Clue {
            window: Some(self.window),
            seen: Seen::Drift {
                of,
                from: Millis(from as u64),
                to: Millis(to as u64),
                window: self.window,
                others,
            },
            confidence: if self.buckets < DRIFT_SURE {
                Confidence::Low
            } else {
                Confidence::Medium
            },
        })
    }
}

/// The first and the last of them, when they rise steadily.
fn rise(medians: &[f64]) -> Option<(f64, f64)> {
    let (from, to) = (*medians.first()?, *medians.last()?);
    let rise = to - from;
    let steps = medians.windows(2).map(|pair| pair[1] - pair[0]);
    let steps: Vec<f64> = steps.collect();
    let up = steps.iter().filter(|step| **step > 0.0).count();
    let is_steady = up >= DRIFT_UP && steps.iter().all(|step| *step <= rise * DRIFT_STEP);
    (rise >= DRIFT_SLOWER && to >= from * DRIFT_TIMES && is_steady).then_some((from, to))
}

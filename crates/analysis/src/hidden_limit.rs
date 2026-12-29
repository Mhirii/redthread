//! Something is full when more users don't get more answers, but only wait longer.

use std::collections::{BTreeMap, HashMap};

use datafusion::arrow::array::Array;

use redthread_core::{
    Clue, Confidence, MeasuredPhase, PhaseKind, SampleKind, SampleOf, Seen, TimeWindow, Timestamp,
};

use crate::left_out::is_left_out;
use crate::limits::{
    FULL_BEFORE, FULL_END, FULL_ERRORS, FULL_LENGTH, FULL_SAMPLES, FULL_THROUGHPUT, FULL_USERS,
    FULL_WAITING,
};
use crate::read::{integers, texts, times};
use crate::run::BUCKET;
use crate::{Error, Run};

/// All requests in a part of the run with about the same number of users.
#[derive(Debug, Clone, Default)]
struct Load {
    users: u64,
    /// In milliseconds, as are the times.
    length: u64,
    samples: u64,
    failures: u64,
    /// The samples of each request, and their times added up.
    requests: HashMap<SampleOf, (u64, u64)>,
}

impl Load {
    fn of(phase: &MeasuredPhase) -> Self {
        let mut load = Self {
            users: phase.phase.users,
            ..Self::default()
        };
        let requests = phase.figures.iter();
        for one in requests.filter(|one| one.kind != SampleKind::UserAction) {
            load.length = one.length.0;
            load.add(&one.of, one.samples, one.failures, one.total.0);
        }
        load
    }

    fn add(&mut self, of: &SampleOf, samples: u64, failures: u64, total: u64) {
        self.samples += samples;
        self.failures += failures;
        let known = self.requests.entry(of.clone()).or_default();
        *known = (known.0 + samples, known.1 + total);
    }

    fn is_enough(&self) -> bool {
        self.length >= FULL_LENGTH
            && self.samples >= FULL_SAMPLES
            && (self.failures as f64) < self.samples as f64 * FULL_ERRORS
    }

    /// Per millisecond.
    fn throughput(&self) -> f64 {
        self.samples as f64 / self.length as f64
    }

    /// The time that each user needs for a request, with the pause.
    fn per_request(&self) -> f64 {
        self.users as f64 / self.throughput()
    }

    /// How much longer a request takes with `more`, on average. Each is compared with itself, so
    /// one that only comes later, and was always slow, adds nothing.
    fn longer_with(&self, more: &Self) -> f64 {
        let longer = more.requests.iter().filter_map(|(of, &(samples, total))| {
            let &(before, total_before) = self.requests.get(of)?;
            let usual = total_before as f64 / before as f64;
            Some(total as f64 - usual * samples as f64)
        });
        longer.sum::<f64>() / more.samples as f64
    }

    fn is_full_with(&self, more: &Self) -> bool {
        more.users as f64 >= self.users as f64 * FULL_USERS
            && more.throughput() < self.throughput() * FULL_THROUGHPUT
            // A test that is paced by a timer has the same throughput without any waiting.
            && self.longer_with(more) >= (more.per_request() - self.per_request()) * FULL_WAITING
    }
}

impl Run {
    pub(crate) async fn hidden_limit(
        &self,
        phases: &[MeasuredPhase],
        left_out: &[TimeWindow],
    ) -> Result<Option<Clue>, Error> {
        let levels = phases
            .iter()
            .filter(|one| matches!(one.phase.kind, PhaseKind::Step | PhaseKind::Steady));
        let mut loads: Vec<Load> = levels.map(Load::of).collect();
        if loads.len() < 2 {
            loads = self.ramp_up(phases, left_out).await?;
        }
        let Some(mut clue) = hidden_limit(loads) else {
            return Ok(None);
        };
        if let Seen::HiddenLimit { users, .. } = clue.seen {
            clue.window = self.time_with(users, phases).await?;
        }
        Ok(Some(clue))
    }

    /// From the first time that there are so many users to the end of the load.
    async fn time_with(
        &self,
        users: u64,
        phases: &[MeasuredPhase],
    ) -> Result<Option<TimeWindow>, Error> {
        let phases = phases.iter().map(|one| one.phase);
        let going = phases.take_while(|one| one.kind != PhaseKind::RampDown);
        let threads = self.threads(None).await?;
        let from = threads.iter().find(|(_, now)| **now >= users);
        let window = from.zip(going.last());
        Ok(window.and_then(|((from, _), last)| TimeWindow::new(*from, last.window.end()).ok()))
    }

    /// The part of the ramp-up with most of the users, and the first one of the same length with
    /// nearly all of them, which can reach into the level.
    async fn ramp_up(
        &self,
        phases: &[MeasuredPhase],
        left_out: &[TimeWindow],
    ) -> Result<Vec<Load>, Error> {
        let phases = phases.iter().map(|one| one.phase);
        let going = phases.take_while(|one| one.kind != PhaseKind::RampDown);
        let Some(until) = going.last().map(|one| one.window.end()) else {
            return Ok(Vec::new());
        };
        let threads = self.threads(None).await?;
        let requests = self.loads().await?;
        let loads = threads.range(..until).filter_map(|(at, &users)| {
            let load = requests.get(at).filter(|_| !is_left_out(left_out, *at))?;
            let load = load.clone();
            Some(Load { users, ..load })
        });
        let loads: Vec<Load> = loads.collect();
        let most = loads.iter().map(|one| one.users).max().unwrap_or(0) as f64;
        let Some(end) = loads
            .iter()
            .position(|one| one.users as f64 >= most * FULL_END)
        else {
            return Ok(Vec::new());
        };
        let (from, to) = FULL_BEFORE;
        let before = loads[..end].iter().filter(|one| {
            let users = one.users as f64;
            users >= most * from && users <= most * to
        });
        let before: Vec<&Load> = before.collect();
        let after = loads[end..]
            .iter()
            .take_while(|one| one.users as f64 >= most * FULL_END);
        let after: Vec<&Load> = after.take(before.len()).collect();
        Ok(vec![together(&before), together(&after)])
    }

    /// What starts in every bucket, without the users.
    async fn loads(&self) -> Result<BTreeMap<Timestamp, Load>, Error> {
        let mut requests: BTreeMap<Timestamp, Load> = BTreeMap::new();
        for batch in self.context.sql(REQUESTS).await?.collect().await? {
            let at = times(&batch, 0)?;
            let (elements, labels) = (texts(&batch, 1)?, texts(&batch, 2)?);
            let (samples, failures) = (integers(&batch, 3)?, integers(&batch, 4)?);
            let total = integers(&batch, 5)?;
            let number = |value: i64| u64::try_from(value).unwrap_or(0);
            for row in 0..batch.num_rows() {
                let of = if elements.is_valid(row) {
                    let id = elements.value(row).parse();
                    SampleOf::Element(id.map_err(|_| Error::NotOurs("counts"))?)
                } else {
                    SampleOf::Label(labels.value(row).to_owned())
                };
                let load = requests.entry(Timestamp::from_millis(at.value(row)));
                let load = load.or_default();
                load.length = BUCKET as u64;
                load.add(
                    &of,
                    number(samples.value(row)),
                    number(failures.value(row)),
                    number(total.value(row)),
                );
            }
        }
        Ok(requests)
    }
}

/// `loads` have different numbers of users.
fn hidden_limit(mut loads: Vec<Load>) -> Option<Clue> {
    loads.retain(Load::is_enough);
    loads.sort_by_key(|one| one.users);
    let most = loads.last()?;
    // With too many users, it can also fall again.
    let highest = loads.iter().map(Load::throughput).fold(0.0, f64::max);
    // The fewest users with which it was full already.
    let full = loads
        .iter()
        .find(|one| one.throughput() * FULL_THROUGHPUT >= highest && one.is_full_with(most))?;
    Some(Clue {
        // Whoever asks knows it.
        window: None,
        seen: Seen::HiddenLimit {
            throughput: (highest * 1_000_000.0).round() as u64,
            users: full.users,
            most_users: most.users,
        },
        confidence: Confidence::Medium,
    })
}

/// With the average number of users.
fn together(loads: &[&Load]) -> Load {
    let users: u64 = loads.iter().map(|one| one.users).sum();
    let mut all = Load {
        users: users / (loads.len() as u64).max(1),
        ..Load::default()
    };
    for one in loads {
        all.length += one.length;
        all.samples += one.samples;
        all.failures += one.failures;
        for (of, (samples, total)) in &one.requests {
            let known = all.requests.entry(of.clone()).or_default();
            *known = (known.0 + samples, known.1 + total);
        }
    }
    all
}

const REQUESTS: &str = "
    SELECT bucket, element, label, sum(samples), sum(failures),
           sum(samples * arrow_cast(elapsed, 'Int64'))
    FROM counts
    WHERE kind <> 'transaction'
    GROUP BY bucket, element, label";

#[cfg(test)]
mod tests {
    use super::*;

    /// A minute with so many of each request, and the milliseconds they take.
    fn load(users: u64, requests: &[(&str, u64, u64)]) -> Load {
        let mut load = Load {
            users,
            length: 60_000,
            ..Load::default()
        };
        for &(name, samples, elapsed) in requests {
            load.add(
                &SampleOf::Label(name.to_owned()),
                samples,
                0,
                samples * elapsed,
            );
        }
        load
    }

    fn seen(loads: Vec<Load>) -> Option<(u64, u64)> {
        hidden_limit(loads).map(|clue| {
            let Seen::HiddenLimit {
                throughput, users, ..
            } = clue.seen
            else {
                panic!("another clue");
            };
            (throughput, users)
        })
    }

    #[test]
    fn a_throughput_that_falls_again_was_highest_at_the_limit() {
        let fast = load(100, &[("Search", 6_000, 100)]);
        let full = load(200, &[("Search", 10_800, 200)]);
        let too_many = load(300, &[("Search", 6_000, 2_100)]);
        assert_eq!(seen(vec![fast, full, too_many]), Some((180_000, 200)));
    }

    #[test]
    fn a_slow_request_that_only_comes_later_is_no_limit() {
        let before = load(200, &[("Search", 6_000, 200)]);
        let after = load(240, &[("Search", 6_000, 200), ("Report", 240, 10_000)]);
        assert_eq!(seen(vec![before, after]), None);
    }
}

//! What the slow requests of a time have in common: a load generator, a results file a pod that the
//! tester saved, or a few users.

use std::collections::BTreeMap;
use std::sync::Arc;

use datafusion::arrow::array::{Array, ArrayRef, Int64Array, StringArray};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::ScalarValue;
use redthread_core::{
    Clue, Confidence, Judged, MeasuredPhase, Percentile, Ratio, SampleKind, SampleOf, Seen,
    SharedBy, Signal, TimeWindow,
};

use crate::clues::longest_level;
use crate::limits::{
    HIGH_SAMPLES, RECORDED, SHARE, SHARE_INCIDENTS, SHARE_POINTS, SHARE_SAMPLES, SHARE_TIMES,
    SHARE_USERS, SLOWER,
};
use crate::read::{integers, texts};
use crate::run::{down_to_bucket, up_to_bucket};
use crate::{DefaultMethod, Error, Method, Run};

/// In each half of the time.
#[derive(Debug, Clone, Copy, Default)]
struct Count {
    all: [u64; 2],
    /// The slow or failed ones.
    hit: [u64; 2],
    /// The times of all, added up. In milliseconds.
    total: u64,
}

impl Count {
    fn add(&mut self, half: usize, (all, hit, total): (u64, u64, u64)) {
        self.all[half] += all;
        self.hit[half] += hit;
        self.total += total;
    }

    fn with(self, other: Self) -> Self {
        let sum = |one: [u64; 2], other: [u64; 2]| [one[0] + other[0], one[1] + other[1]];
        Self {
            all: sum(self.all, other.all),
            hit: sum(self.hit, other.hit),
            total: self.total + other.total,
        }
    }

    fn hits(&self) -> u64 {
        self.hit.iter().sum()
    }

    /// How many of the hit ones of `whole` are in this, and how many of all.
    fn share_of(&self, whole: &Self) -> (f64, f64) {
        let all: u64 = self.all.iter().sum();
        let of: u64 = whole.all.iter().sum();
        (share(self.hits(), whole.hits()), share(all, of))
    }

    /// On average, against the rest of `whole`. Some samples are always the slowest, even when they
    /// are hardly slower.
    fn is_slower_than_rest_of(&self, whole: &Self) -> bool {
        let count = |one: &Self| one.all.iter().sum::<u64>();
        let average = |total: u64, count: u64| total as f64 / count.max(1) as f64;
        let own = average(self.total, count(self));
        let rest = average(whole.total - self.total, count(whole) - count(self));
        own >= rest * SHARE_TIMES && own >= rest + SLOWER
    }

    fn stands_out_of(&self, whole: &Self) -> bool {
        let stands_out = |(hit, all): (f64, f64)| hit >= SHARE && hit - all >= SHARE_POINTS;
        let halves = (0..2).all(|half| {
            let hit = share(self.hit[half], whole.hit[half]);
            stands_out((hit, share(self.all[half], whole.all[half])))
        });
        halves && stands_out(self.share_of(whole))
    }
}

fn share(part: u64, whole: u64) -> f64 {
    part as f64 / whole.max(1) as f64
}

fn ratio(share: f64) -> Ratio {
    Ratio::new((share * 1_000_000.0).round() as u32).unwrap_or_default()
}

/// One request in a time, by where its samples came from.
#[derive(Default)]
struct Places {
    whole: Count,
    generators: BTreeMap<String, Count>,
    files: BTreeMap<u32, Count>,
    /// Only those that worked: after a failure, a request can carry the pod of the one before.
    worked: Count,
    recorded: BTreeMap<String, Count>,
    /// With their file, because the same name in two of them is another user.
    users: BTreeMap<(u32, String), Count>,
}

impl Places {
    /// The one place that most of the hit ones share. A load generator explains its file and its
    /// users, so it comes first.
    fn shared(&self, failed: bool, column: Option<&str>) -> Option<(SharedBy, Count, Count)> {
        if self.whole.hits() < SHARE_SAMPLES {
            return None;
        }
        let stands_out = |count: &Count| {
            count.stands_out_of(&self.whole)
                && (failed || count.is_slower_than_rest_of(&self.whole))
        };
        let mut generators = self.generators.iter();
        if let Some((name, count)) = generators.find(|(_, count)| stands_out(count)) {
            let by = SharedBy::LoadGenerator { name: name.clone() };
            return Some((by, *count, self.whole));
        }
        let mut files = self.files.iter();
        if let Some((number, count)) = files.find(|(_, count)| stands_out(count)) {
            return Some((
                SharedBy::File {
                    number: *number + 1,
                },
                *count,
                self.whole,
            ));
        }
        if let Some(column) = column.filter(|_| !failed && self.worked.hits() >= SHARE_SAMPLES) {
            let stands_out = |count: &Count| {
                count.stands_out_of(&self.worked) && count.is_slower_than_rest_of(&self.worked)
            };
            let mut recorded = self.recorded.iter();
            if let Some((value, count)) = recorded.find(|(_, count)| stands_out(count)) {
                let by = SharedBy::Recorded {
                    column: column.to_owned(),
                    value: value.clone(),
                };
                return Some((by, *count, self.worked));
            }
        }
        let mut users: Vec<_> = self.users.iter().collect();
        // The first of several, so that they are the same every time.
        users.sort_by_key(|(_, count)| std::cmp::Reverse(count.hits()));
        users.retain(|(_, count)| count.hits() > 0);
        // As few as it takes, so that nobody is named who is as fast as the others.
        (1..=SHARE_USERS.min(users.len())).find_map(|few| {
            let few = &users[..few];
            let counts = few.iter().map(|(_, count)| **count);
            let count = counts.fold(Count::default(), Count::with);
            let mut names: Vec<String> = few.iter().map(|((_, name), _)| name.clone()).collect();
            names.sort();
            stands_out(&count).then_some((SharedBy::Users { names }, count, self.whole))
        })
    }
}

/// A time to look at.
struct Look {
    window: TimeWindow,
    /// The failed ones and not the slow ones.
    failed: bool,
    /// Slow is longer than usual outside of the time, and not longer than most in it.
    is_incident: bool,
}

impl Run {
    pub(crate) async fn shares(
        &self,
        phases: &[MeasuredPhase],
        left_out: &[TimeWindow],
        judged: Option<&Judged>,
        recorded: Option<&Recorded>,
    ) -> Result<Vec<Clue>, Error> {
        let column = recorded.filter(|one| one.is_place);
        let column = column.map(|one| one.column.as_str());
        let incidents = judged.map_or(&[][..], |one| &one.detected.incidents);
        let mut looks: Vec<Look> = incidents
            .iter()
            .take(SHARE_INCIDENTS)
            .map(|one| Look {
                window: one.window,
                failed: one.signal == Signal::Errors,
                is_incident: true,
            })
            .collect();
        let level = longest_level(phases).map(|at| &phases[at]);
        looks.extend(level.map(|one| Look {
            window: one.phase.window,
            failed: false,
            is_incident: false,
        }));
        let mut clues: Vec<Clue> = Vec::new();
        for look in looks {
            let Some(clue) = self.shared(&look, left_out, column).await? else {
                continue;
            };
            let place = |clue: &Clue| match &clue.seen {
                Seen::Shared { by, .. } => Some(by.clone()),
                Seen::HiddenLimit { .. }
                | Seen::Rhythm { .. }
                | Seen::FailureRhythm { .. }
                | Seen::Drift { .. } => None,
            };
            // The same place at another time is no second clue.
            if clues.iter().all(|one| place(one) != place(&clue)) {
                clues.push(clue);
            }
        }
        Ok(clues)
    }

    /// The request with the most hit ones that share a place.
    async fn shared(
        &self,
        look: &Look,
        left_out: &[TimeWindow],
        column: Option<&str>,
    ) -> Result<Option<Clue>, Error> {
        let Some(span) = self.span() else {
            return Ok(None);
        };
        // What is detected goes by all of the run.
        let (part, without) = if look.is_incident {
            (span, whole_buckets(look.window))
        } else {
            (look.window, left_out.to_vec())
        };
        let usual = DefaultMethod.figures(self, part, &without, &[Percentile::P90]);
        let usual = usual.await?.into_iter().filter_map(|one| {
            let known = one.kind != SampleKind::UserAction && one.samples >= HIGH_SAMPLES;
            let p90 = one.percentiles.get(&Percentile::P90).filter(|_| known)?;
            Some((one.of, i64::try_from(p90.0).ok()?))
        });
        let usual: Vec<(SampleOf, i64)> = usual.collect();
        if usual.is_empty() {
            return Ok(None);
        }
        let left_out = if look.is_incident { &[] } else { left_out };
        let places = self.places(look, left_out, &usual, column).await?;
        let shared = usual.iter().zip(&places).filter_map(|((of, _), places)| {
            let (by, count, whole) = places.shared(look.failed, column)?;
            Some((of, by, count, whole))
        });
        // The first of several, so that it is the same one every time.
        let shared: Vec<_> = shared.collect();
        let worst = shared.into_iter().rev();
        Ok(worst
            .max_by_key(|(_, _, count, _)| count.hits())
            .map(|(of, by, count, whole)| {
                let (among_them, among_all) = count.share_of(&whole);
                Clue {
                    window: Some(look.window),
                    confidence: match by {
                        SharedBy::LoadGenerator { .. } | SharedBy::File { .. } => Confidence::High,
                        SharedBy::Recorded { .. } | SharedBy::Users { .. } => Confidence::Medium,
                    },
                    seen: Seen::Shared {
                        by,
                        of: of.clone(),
                        window: look.window,
                        failed: look.failed,
                        among_them: ratio(among_them),
                        among_all: ratio(among_all),
                    },
                }
            }))
    }

    /// For each request of `usual`, in the same order.
    async fn places(
        &self,
        look: &Look,
        left_out: &[TimeWindow],
        usual: &[(SampleOf, i64)],
        column: Option<&str>,
    ) -> Result<Vec<Places>, Error> {
        let mut places: Vec<Places> = usual.iter().map(|_| Places::default()).collect();
        let names = usual.iter().map(|(of, _)| match of {
            SampleOf::Element(element) => Some(element.to_string()),
            SampleOf::Label(label) => Some(label.clone()),
        });
        let columns: [(&str, ArrayRef); 3] = [
            ("name", Arc::new(names.collect::<StringArray>())),
            (
                "at",
                Arc::new((0..usual.len() as i64).collect::<Int64Array>()),
            ),
            (
                "p90",
                Arc::new(usual.iter().map(|(_, p90)| *p90).collect::<Int64Array>()),
            ),
        ];
        let usual = RecordBatch::try_from_iter(columns)?;
        self.context.register_batch("usual", usual)?;
        let answer = self.context.sql(&query(look, left_out)).await;
        // The name comes from the file, so it is given as a value and never as part of the SQL.
        let named = vec![("column", ScalarValue::Utf8(column.map(str::to_owned)))];
        let answer = match answer.and_then(|table| table.with_param_values(named)) {
            Ok(table) => table.collect().await,
            Err(error) => Err(error),
        };
        self.context.deregister_table("usual")?;
        for batch in answer? {
            let (at, half, file) = (
                integers(&batch, 0)?,
                integers(&batch, 1)?,
                integers(&batch, 2)?,
            );
            let (generators, threads) = (texts(&batch, 3)?, texts(&batch, 4)?);
            let (all, hit) = (integers(&batch, 5)?, integers(&batch, 6)?);
            let total = integers(&batch, 7)?;
            let (worked, recorded) = (integers(&batch, 8)?, texts(&batch, 9)?);
            let number = |value: i64| u64::try_from(value).unwrap_or(0);
            for row in 0..batch.num_rows() {
                let at = usize::try_from(at.value(row)).unwrap_or(usize::MAX);
                let Some(places) = places.get_mut(at) else {
                    continue;
                };
                let half = usize::from(half.value(row) != 0);
                let count = (
                    number(all.value(row)),
                    number(hit.value(row)),
                    number(total.value(row)),
                );
                let file = u32::try_from(file.value(row)).unwrap_or(0);
                places.whole.add(half, count);
                let of_file = places.files.entry(file).or_default();
                of_file.add(half, count);
                if worked.value(row) != 0 {
                    places.worked.add(half, count);
                    if recorded.is_valid(row) {
                        let value = recorded.value(row).to_owned();
                        let of_value = places.recorded.entry(value).or_default();
                        of_value.add(half, count);
                    }
                }
                if generators.is_valid(row) {
                    let generator = generators.value(row).to_owned();
                    let generator = places.generators.entry(generator).or_default();
                    generator.add(half, count);
                }
                if threads.is_valid(row) {
                    let user = (file, threads.value(row).to_owned());
                    places.users.entry(user).or_default().add(half, count);
                }
            }
        }
        Ok(places)
    }
}

/// What the tester saved with each request, such as the pod that answered.
pub(crate) struct Recorded {
    pub(crate) column: String,
    /// It has few enough values for a pod or a cluster.
    pub(crate) is_place: bool,
}

impl Run {
    /// When the files have several, the first one that can be a place.
    pub(crate) async fn recorded(&self) -> Result<Option<Recorded>, Error> {
        let answer = self.context.sql(&recorded_as()).await?.collect().await?;
        for batch in answer {
            if batch.num_rows() > 0 {
                let (names, values) = (texts(&batch, 0)?, integers(&batch, 1)?);
                return Ok(Some(Recorded {
                    column: names.value(0).to_owned(),
                    is_place: usize::try_from(values.value(0)).is_ok_and(|one| one <= RECORDED),
                }));
            }
        }
        Ok(None)
    }
}

fn recorded_as() -> String {
    format!(
        "SELECT recorded_as, count(DISTINCT recorded) AS different
         FROM rows
         WHERE recorded IS NOT NULL
         GROUP BY recorded_as
         ORDER BY count(DISTINCT recorded) > {RECORDED}, recorded_as
         LIMIT 1"
    )
}

fn whole_buckets(window: TimeWindow) -> Vec<TimeWindow> {
    let at = redthread_core::Timestamp::from_millis;
    let start = at(down_to_bucket(window.start().as_millis()));
    let end = at(up_to_bucket(window.end().as_millis()));
    TimeWindow::new(start, end).into_iter().collect()
}

fn query(look: &Look, left_out: &[TimeWindow]) -> String {
    let start = down_to_bucket(look.window.start().as_millis());
    let end = up_to_bucket(look.window.end().as_millis());
    let middle = i64::midpoint(start, end);
    let hit = if look.failed {
        "NOT timed.success"
    } else {
        "arrow_cast(timed.elapsed, 'Int64') > usual.p90"
    };
    let but = left_out.iter().map(|one| {
        let (from, until) = (one.start().as_millis(), one.end().as_millis());
        format!(" AND (starts < {from} OR starts >= {until})")
    });
    let but: String = but.collect();
    format!(
        "SELECT at, CASE WHEN starts < {middle} THEN 0 ELSE 1 END AS half, file, injector, thread,
                count(*) AS every, count(*) FILTER (WHERE hit) AS hits, sum(elapsed) AS total,
                worked, recorded
         FROM (
             SELECT usual.at, timed.file, timed.injector, timed.thread, {hit} AS hit,
                    arrow_cast(timed.start, 'Int64') AS starts,
                    arrow_cast(timed.elapsed, 'Int64') AS elapsed,
                    CASE WHEN timed.success THEN 1 ELSE 0 END AS worked,
                    CASE WHEN timed.recorded_as = $column THEN timed.recorded END AS recorded
             FROM timed
             JOIN usual ON usual.name = coalesce(timed.element, timed.label)
             LEFT JOIN elements ON elements.element = timed.element
             WHERE coalesce(elements.kind, timed.kind) <> 'transaction'
         )
         WHERE starts >= {start} AND starts < {end}{but}
         GROUP BY 1, 2, 3, 4, 5, 9, 10"
    )
}

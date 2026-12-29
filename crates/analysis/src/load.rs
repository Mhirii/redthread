//! What the load really was: who made it, how many users were planned, and how much they paused.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use datafusion::prelude::SessionContext;
use redthread_core::{PlannedUsers, Ratio, RunLoad, Timestamp};
use redthread_script::Script;

use crate::limits::{TOTAL_LEAST, TOTAL_MOST};
use crate::phases::most_planned;
use crate::read::{integers, texts};
use crate::run::{BUCKET, Injectors};
use crate::{Error, Run};

/// What the names of the threads say.
pub(crate) struct Threads {
    generators: usize,
    /// The files in which every row already holds the threads of all load generators.
    pub(crate) totals: BTreeSet<u32>,
    /// Of the time that threads were on their way through the script, the part without a request.
    without_request: Option<Ratio>,
}

/// A thread is there from its first row to its last, and on its way from its first request to its
/// last, without the waits before it starts the script again. Then it goes back to an earlier
/// request in another part of its thread group, or to its first one. Going back inside a part is a
/// loop there. A thread that only waits like that shows no pauses, so it doesn't count. Requests
/// that run at once in one thread can add up to more than its time.
const THREADS: &str = "
    SELECT file, injector, since, until, requests,
           CASE WHEN steps > 0 THEN on_its_way ELSE 0 END AS there,
           CASE WHEN steps > 0 THEN least(running, on_its_way) ELSE 0 END AS running
    FROM (
        SELECT file, injector, thread,
               arrow_cast(min(started_in), 'Int64') AS since,
               arrow_cast(max(ended_in), 'Int64') AS until,
               count(*) FILTER (WHERE is_request) AS requests,
               count(*) FILTER (WHERE is_request AND before IS NOT NULL AND NOT starts_again)
                   AS steps,
               greatest(max(ended) FILTER (WHERE is_request)
                        - min(start) FILTER (WHERE is_request)
                        - coalesce(sum(greatest(start - before, 0))
                                       FILTER (WHERE is_request AND starts_again), 0), 0)
                   AS on_its_way,
               sum(elapsed) FILTER (WHERE is_request) AS running
        FROM (
            SELECT *, before IS NOT NULL AND coalesce(
                       place <= place_before
                       AND (part <> part_before OR part = element OR place = first_place), false)
                   AS starts_again
            FROM (
                SELECT *,
                       max(ended) OVER (PARTITION BY file, injector, thread, is_request ORDER BY start, ended
                           ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS before,
                       lag(place) OVER (PARTITION BY file, injector, thread, is_request ORDER BY start, ended) AS place_before,
                       lag(part) OVER (PARTITION BY file, injector, thread, is_request ORDER BY start, ended) AS part_before,
                       min(place) OVER (PARTITION BY file, injector, thread, is_request) AS first_place
                FROM (
                    SELECT timed.file, coalesce(timed.injector, '') AS injector, timed.thread,
                           timed.started_in, timed.ended_in, timed.element,
                           arrow_cast(timed.start, 'Int64') AS start,
                           arrow_cast(timed.ended, 'Int64') AS ended,
                           arrow_cast(timed.elapsed, 'Int64') AS elapsed,
                           coalesce(elements.kind, timed.kind) = 'request' AS is_request,
                           elements.place, elements.part
                    FROM timed LEFT JOIN elements ON elements.element = timed.element
                    WHERE timed.thread IS NOT NULL
                )
            )
        )
        GROUP BY 1, 2, 3
    )";

/// How many threads of each load generator come and go, by the time.
type Changes = BTreeMap<i64, BTreeMap<String, i64>>;

/// `counts` holds what the rows say.
pub(crate) async fn threads(
    context: &SessionContext,
    counts: &Injectors,
) -> Result<Threads, Error> {
    let mut files: BTreeMap<u32, Changes> = BTreeMap::new();
    let mut with_requests = BTreeSet::new();
    let (mut there, mut running) = (0, 0);
    for batch in context.sql(THREADS).await?.collect().await? {
        let (file, injector) = (integers(&batch, 0)?, texts(&batch, 1)?);
        let (since, until) = (integers(&batch, 2)?, integers(&batch, 3)?);
        let requests = integers(&batch, 4)?;
        let (all, busy) = (integers(&batch, 5)?, integers(&batch, 6)?);
        for row in 0..batch.num_rows() {
            let number = u32::try_from(file.value(row)).map_err(|_| Error::NotOurs("rows"))?;
            let changes = files.entry(number).or_default();
            for (at, change) in [(since.value(row), 1), (until.value(row) + BUCKET, -1)] {
                let injector = injector.value(row).to_owned();
                *changes.entry(at).or_default().entry(injector).or_default() += change;
            }
            if requests.value(row) > 0 {
                with_requests.insert(number);
                there += all.value(row);
                running += busy.value(row);
            }
        }
    }
    let holds_totals = |(file, changes): (&u32, &Changes)| {
        let (at, threads) = most_threads(changes)?;
        let says = |injector: &String| Some(counts.get(&(*file, injector.clone()))?.at(at));
        let near = |all: u64| {
            let all = all.saturating_mul(100);
            (threads.all * TOTAL_LEAST..=threads.all * TOTAL_MOST).contains(&all)
        };
        let is_total = |injector| says(injector).is_some_and(near);
        threads.injectors.iter().all(is_total).then_some(*file)
    };
    // User actions hide the pauses inside.
    let is_known = there > 0 && with_requests.len() == files.len();
    Ok(Threads {
        generators: counts.len(),
        totals: files.iter().filter_map(holds_totals).collect(),
        without_request: is_known.then(|| share(there - running, there)).flatten(),
    })
}

struct Most {
    all: u64,
    injectors: Vec<String>,
}

/// When a file has the most threads, among the times with two load generators or more. It is the
/// last 10 s with so many: in the first ones, no request of a load generator may have ended yet.
fn most_threads(changes: &Changes) -> Option<(i64, Most)> {
    let mut now: HashMap<&String, i64> = HashMap::new();
    let mut most: Option<(i64, Most)> = None;
    let next = changes.keys().skip(1).map(|next| next - BUCKET);
    for (changes, at) in changes.values().zip(next) {
        for (injector, change) in changes {
            *now.entry(injector).or_default() += change;
        }
        now.retain(|_, threads| *threads > 0);
        let all = now.values().sum::<i64>().unsigned_abs();
        if now.len() > 1 && most.as_ref().is_none_or(|(_, most)| most.all <= all) {
            let injectors = now.keys().map(|&injector| injector.clone()).collect();
            most = Some((at, Most { all, injectors }));
        }
    }
    most
}

fn share(part: i64, all: i64) -> Option<Ratio> {
    let millionths = i128::from(part) * 1_000_000 / i128::from(all.max(1));
    Ratio::new(u32::try_from(millionths).ok()?).ok()
}

impl Run {
    /// `None` when the results don't say how many threads there were.
    pub(crate) async fn load(&self, script: &Script) -> Result<Option<RunLoad>, Error> {
        let users: BTreeMap<Timestamp, u64> = self.threads(None).await?;
        let Some(&most_users) = users.values().max() else {
            return Ok(None);
        };
        let generators = self.names.generators;
        let planned = if self.has_a_gap_between_files().await? {
            None
        } else {
            most_planned(script)
        };
        let planned = planned.map(|(users, by_property)| PlannedUsers {
            // Each load generator runs the whole script.
            users: users * generators as u64,
            by_property,
        });
        Ok(Some(RunLoad {
            generators: u32::try_from(generators).unwrap_or(u32::MAX),
            counted_once: !self.names.totals.is_empty(),
            planned,
            most_users,
            without_request: self.names.without_request,
        }))
    }
}

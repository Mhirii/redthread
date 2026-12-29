//! Ramp-up, levels and climbs of a run, from the load of its script and the active threads.

use std::collections::BTreeMap;
use std::ops::Range;
use std::time::Duration;

use redthread_core::{
    GroupLoad, LoadShape, Loops, MovedEdges, Phase, PhaseKind, PhaseSource, Phases, Stage,
    TimeWindow, Timestamp,
};
use redthread_script::Script;

use crate::run::{BUCKET, down_to_bucket, up_to_bucket};
use crate::{Error, Run};

/// Buckets that a level lasts at least.
const LEVEL: usize = 6;
/// Buckets that the threads may be off plan.
const OFF_PLAN: usize = 3;

/// In percent. A level goes on while no more of its users are lost, and a slow climb rises by less
/// than this at once.
const SMALL: u64 = 5;

impl Run {
    /// One after the other from the first start to the last end, on whole buckets. The script plans
    /// them. The active threads win when they are more than 30 s off plan, and decide alone when
    /// the script doesn't say enough. Empty without rows.
    pub async fn phases(&self, script: &Script) -> Result<Phases, Error> {
        Ok(self.phases_with(script, None).await?.0)
    }

    /// The same, and next to them the phases with the edges that a person moved. `None` without
    /// any, and when they don't fit.
    pub async fn phases_with(
        &self,
        script: &Script,
        edges: Option<&MovedEdges>,
    ) -> Result<(Phases, Option<Vec<Phase>>), Error> {
        let (guess, users) = self.guess(script).await?;
        let windows = edges.and_then(|edges| edges.on(&guess.phases).ok());
        let moved = windows.and_then(|windows| {
            let phases = guess.phases.iter().zip(windows);
            let phases = phases.map(|(phase, window)| users.between(phase.kind, window));
            phases.collect()
        });
        Ok((guess, moved))
    }

    /// Also returns the users that were seen.
    async fn guess(&self, script: &Script) -> Result<(Phases, Users), Error> {
        let Some(span) = self.span() else {
            let phases = Phases {
                phases: Vec::new(),
                source: PhaseSource::Unknown,
                is_held: false,
            };
            let nobody = Users {
                start: 0,
                counts: Vec::new(),
            };
            return Ok((phases, nobody));
        };
        let mut main = Vec::new();
        for load in script.load.iter().filter(|load| load.stage == Stage::Main) {
            main.push((load, self.span_of(load.element).await?));
        }
        // JMeter runs the groups that set up and tear down before and after all others.
        let ran = || main.iter().filter_map(|(_, ran)| *ran);
        let first = ran().map(TimeWindow::start).min().unwrap_or(span.start());
        let last = ran().map(TimeWindow::end).max().unwrap_or(span.end());
        let mut active = self.threads(None).await?;
        active.retain(|at, _| down_to_bucket(first.as_millis()) <= at.as_millis() && *at < last);

        let may_differ = |(load, _): &Group| script.load_may_differ.contains(&load.element);
        let is_usable =
            (main.len() < 2 || !script.one_group_at_a_time) && !main.iter().any(may_differ);
        let main = if is_usable { main } else { Vec::new() };
        Ok(find(span, &main, &active))
    }
}

/// The users in each bucket of the run.
struct Users {
    start: i64,
    counts: Vec<u64>,
}

impl Users {
    /// At the start of each bucket and the most in it, by the script. `None` when it doesn't say
    /// enough.
    fn planned(start: i64, buckets: usize, main: &[Group]) -> Option<(Self, Self)> {
        // The first group that ran says when the test began.
        let begins = main.iter().filter_map(|(load, ran)| {
            let delay = delay(load.shape.as_ref()?)?;
            Some(ran.as_ref()?.start().as_millis() - delay)
        });
        let begin = begins.min()?;
        let groups = main.iter().map(|(load, ran)| {
            let last = ran.map_or(begin, |ran| ran.end().as_millis());
            Plan::new(load.shape.as_ref()?, last - begin)
        });
        let groups: Vec<Plan> = groups.collect::<Option<_>>()?;
        let counts = (0..buckets).map(|bucket| {
            let since = start + bucket as i64 * BUCKET - begin;
            let users = |since| -> u64 { groups.iter().map(|group| group.users(since)).sum() };
            let within = (since..since + BUCKET).step_by(1_000).map(users);
            (users(since), within.max().unwrap_or(0))
        });
        let (at_start, most) = counts.unzip();
        Some((
            Self {
                start,
                counts: at_start,
            },
            Self {
                start,
                counts: most,
            },
        ))
    }

    fn active(start: i64, buckets: usize, active: &BTreeMap<Timestamp, u64>) -> Self {
        let counts = (0..buckets).map(|bucket| {
            let at = Timestamp::from_millis(start + bucket as i64 * BUCKET);
            active.get(&at).copied().unwrap_or(0)
        });
        Self {
            start,
            counts: counts.collect(),
        }
    }

    fn peak(&self) -> u64 {
        self.counts.iter().copied().max().unwrap_or(0)
    }

    /// 60 s or more in which the users change by at most 1% of the peak. It goes on while no more
    /// than 5% of its users are lost.
    fn levels(&self) -> Vec<Range<usize>> {
        let allowed = self.peak() / 100;
        let mut levels = Vec::new();
        let mut start = 0;
        while start < self.counts.len() {
            let (mut least, mut most) = (self.counts[start], self.counts[start]);
            let same = self.counts[start..].iter().take_while(|&&users| {
                least = least.min(users);
                most = most.max(users);
                least > 0 && most - least <= allowed
            });
            let end = start + same.count();
            if end - start >= LEVEL {
                let most = self.counts[start..end].iter().copied().max().unwrap_or(0);
                let lost = self.counts[end..]
                    .iter()
                    .take_while(|&&users| users <= most && users * 100 >= most * (100 - SMALL));
                let end = end + lost.count();
                levels.push(start..end);
                start = end;
            } else {
                start += 1;
            }
        }
        self.without_the_end(self.without_slow_climbs(&levels))
    }

    /// When users leave one after the other, the end looks like short levels with fewer and fewer.
    /// After the level with the most users, only one that lasts a tenth as long counts.
    fn without_the_end(&self, mut levels: Vec<Range<usize>>) -> Vec<Range<usize>> {
        let most = |level: &Range<usize>| self.counts[level.clone()].iter().max().copied();
        let Some(highest) = levels.iter().max_by_key(|level| most(level)).cloned() else {
            return levels;
        };
        while let Some(last) = levels.last()
            && most(last) < most(&highest)
            && last.len() * 10 < highest.len()
        {
            levels.pop();
        }
        levels
    }

    /// When few users are added per minute, a climb looks like many small levels. Only the last of
    /// three or more counts, when each has less than 5% of the peak on top of the one before.
    fn without_slow_climbs(&self, levels: &[Range<usize>]) -> Vec<Range<usize>> {
        let most = |level: &Range<usize>| self.counts[level.clone()].iter().max().copied();
        let climbs = |pair: &[Range<usize>]| {
            let (before, after) = (most(&pair[0]).unwrap_or(0), most(&pair[1]).unwrap_or(0));
            before < after
                && (after - before) * 100 < self.peak() * SMALL
                && pair[1].start < pair[0].end + LEVEL
        };
        let climbs: Vec<bool> = levels.windows(2).map(climbs).collect();
        let is_climb = |at: usize| climbs.get(at).copied().unwrap_or(false);
        let kept = levels.iter().enumerate().filter(|&(at, _)| {
            let around = is_climb(at + 1) || at.checked_sub(1).is_some_and(is_climb);
            !(is_climb(at) && around)
        });
        kept.map(|(_, level)| level.clone()).collect()
    }

    /// From the first to the last time with 95% of the peak.
    fn near_the_peak(&self) -> Range<usize> {
        let near = |users: &u64| users * 100 >= self.peak() * 95;
        let first = self.counts.iter().position(near).unwrap_or(0);
        let last = self.counts.iter().rposition(near);
        first..last.map_or(self.counts.len(), |last| last + 1)
    }

    /// `seen` says how many users there were in each.
    fn phases(&self, seen: &Self) -> Vec<Phase> {
        let all = self.counts.len();
        let mut levels = self.levels();
        let kind = if levels.len() > 1 {
            PhaseKind::Step
        } else {
            PhaseKind::Steady
        };
        if levels.is_empty() {
            levels.push(self.near_the_peak());
        }
        // The first requests of a test and the last ones on their way are no phase of their own.
        if let Some(first) = levels.first_mut().filter(|first| first.start <= 1) {
            first.start = 0;
        }
        if let Some(last) = levels.last_mut().filter(|last| last.end + 1 >= all) {
            last.end = all;
        }
        let mut phases = Vec::new();
        let mut before = 0;
        for level in levels {
            let rise = if before == 0 {
                PhaseKind::RampUp
            } else {
                PhaseKind::Climb
            };
            phases.extend(seen.phase(rise, before..level.start));
            before = level.end;
            phases.extend(seen.phase(kind, level));
        }
        let most = |buckets: Range<usize>| self.counts[buckets].iter().max();
        let last = if most(before..all) > most(before - 1..before) {
            PhaseKind::Climb
        } else {
            PhaseKind::RampDown
        };
        phases.extend(seen.phase(last, before..all));
        phases
    }

    fn between(&self, kind: PhaseKind, window: TimeWindow) -> Option<Phase> {
        let bucket = |at: Timestamp| usize::try_from((at.as_millis() - self.start) / BUCKET).ok();
        self.phase(kind, bucket(window.start())?..bucket(window.end())?)
    }

    fn phase(&self, kind: PhaseKind, buckets: Range<usize>) -> Option<Phase> {
        let at = |bucket: usize| Timestamp::from_millis(self.start + bucket as i64 * BUCKET);
        let window = TimeWindow::new(at(buckets.start), at(buckets.end)).ok()?;
        let mut counts = self.counts.get(buckets)?.to_vec();
        counts.sort_unstable();
        // The first or last 10 s of a level can hold a part of the climb.
        let users = match kind {
            PhaseKind::Steady | PhaseKind::Step => counts.get(counts.len() / 2),
            PhaseKind::RampUp | PhaseKind::Climb | PhaseKind::RampDown => counts.last(),
        };
        let users = *users?;
        Some(Phase {
            kind,
            window,
            users,
        })
    }
}

/// A thread group with the time from its first start to its last end. `None` when it never ran.
type Group<'a> = (&'a GroupLoad, Option<TimeWindow>);

/// When the threads of one group start and stop, in milliseconds since the start of the test.
struct Plan {
    threads: i64,
    delay: i64,
    ramp_up: i64,
    end: i64,
}

impl Plan {
    /// `last` is when it ended. Loops or a person can end it before its duration does.
    fn new(shape: &LoadShape, last: i64) -> Option<Self> {
        let delay = delay(shape)?;
        let end = match &shape.duration {
            Some(duration) if ends_by_loops(shape) => last.min(delay + millis(duration.value?)?),
            Some(duration) => delay + millis(duration.value?)?,
            None => last,
        };
        Some(Self {
            threads: shape.threads.value?.into(),
            delay,
            ramp_up: millis(shape.ramp_up.value?)?,
            end,
        })
    }

    fn users(&self, since: i64) -> u64 {
        let since_first = since - self.delay;
        if since_first < 0 || self.end <= since {
            return 0;
        }
        // JMeter spreads the starts evenly, the first one at once.
        let started = match self.ramp_up {
            0 => self.threads,
            ramp_up => (since_first * self.threads / ramp_up + 1).min(self.threads),
        };
        started.unsigned_abs()
    }
}

fn millis(time: Duration) -> Option<i64> {
    i64::try_from(time.as_millis()).ok()
}

fn delay(shape: &LoadShape) -> Option<i64> {
    match &shape.delay {
        Some(delay) => millis(delay.value?),
        None => Some(0),
    }
}

/// Enough for any test, and small enough to count with.
const FOREVER: i64 = 10 * 365 * 24 * 3_600_000;

/// The most threads that the main groups have at once by their own schedule, and whether a property
/// can change them. `None` when loops end a group, or when the groups don't run together.
pub(crate) fn most_planned(script: &Script) -> Option<(u64, bool)> {
    let main = script.load.iter().filter(|load| load.stage == Stage::Main);
    let main: Vec<&GroupLoad> = main.collect();
    if main.len() > 1 && script.one_group_at_a_time {
        return None;
    }
    let plans = main.iter().map(|load| {
        let shape = load.shape.as_ref()?;
        if ends_by_loops(shape) {
            return None;
        }
        Plan::new(shape, FOREVER)
    });
    let plans: Vec<Plan> = plans.collect::<Option<_>>()?;
    // Nobody leaves before a group ends, so the most are there right before one of the ends.
    let users = |since: i64| -> u64 { plans.iter().map(|plan| plan.users(since)).sum() };
    let most = plans.iter().map(|plan| users(plan.end - 1)).max()?;
    let by_property = main
        .iter()
        .any(|load| script.load_may_differ.contains(&load.element));
    (most > 0).then_some((most, by_property))
}

/// How long that takes, the script can't say.
fn ends_by_loops(shape: &LoadShape) -> bool {
    match shape.loops.value {
        Some(Loops::Times(_)) => true,
        Some(Loops::Forever) => false,
        None => shape.duration.is_none(),
    }
}

fn find(span: TimeWindow, main: &[Group], active: &BTreeMap<Timestamp, u64>) -> (Phases, Users) {
    let start = down_to_bucket(span.start().as_millis());
    let end = up_to_bucket(span.end().as_millis()).max(start + BUCKET);
    let buckets = usize::try_from((end - start) / BUCKET).unwrap_or(0);
    let planned = Users::planned(start, buckets, main).filter(|(plan, _)| plan.peak() > 0);
    let mut seen = Users::active(start, buckets, active);
    let is_seen = seen.peak() > 0;
    if let Some((plan, _)) = &planned {
        // Until the first sample ends, nothing else says how many there are.
        let unknown = seen.counts.iter().take_while(|&&users| users == 0).count();
        seen.counts[..unknown].copy_from_slice(&plan.counts[..unknown]);
    }
    let mut shapes = main.iter().filter_map(|(load, _)| load.shape.as_ref());
    let has_an_end = !shapes.any(ends_by_loops);
    let is_held = |users: &Users| !users.levels().is_empty();
    let ((phases, is_held), source, users) = match planned {
        Some((plan, _)) if !is_seen => (
            (plan.phases(&plan), is_held(&plan)),
            PhaseSource::Plan,
            plan,
        ),
        Some((plan, most)) if has_an_end && same_levels(&most, &seen) => (
            (plan.phases(&seen), is_held(&plan)),
            PhaseSource::Plan,
            seen,
        ),
        found => {
            let source = match found {
                Some(_) if has_an_end => PhaseSource::OffPlan,
                _ if is_seen => PhaseSource::Threads,
                _ => PhaseSource::Unknown,
            };
            ((seen.phases(&seen), is_held(&seen)), source, seen)
        }
    };
    let phases = Phases {
        phases,
        source,
        is_held,
    };
    (phases, users)
}

/// Both with the most users in each bucket.
fn same_levels(plan: &Users, seen: &Users) -> bool {
    let levels = |users: &Users| {
        let phases = users.phases(users).into_iter();
        let level = |phase: &Phase| matches!(phase.kind, PhaseKind::Steady | PhaseKind::Step);
        phases.filter(level).map(|phase| phase.window).collect()
    };
    let (plan, mut seen): (Vec<TimeWindow>, Vec<TimeWindow>) = (levels(plan), levels(seen));
    let off = |one: Timestamp, other: Timestamp| one.as_millis() - other.as_millis();
    let allowed = OFF_PLAN as i64 * BUCKET;
    // Those that still wait for their last answer are no level.
    if let Some(last) = plan.last() {
        seen.retain(|level| off(level.start(), last.end()) < -allowed);
    }
    let near = |(plan, seen): (&TimeWindow, &TimeWindow)| {
        off(plan.start(), seen.start()).abs() <= allowed
            && off(plan.end(), seen.end()).abs() <= allowed
    };
    plan.len() == seen.len() && plan.iter().zip(&seen).all(near)
}

//! Metrics that reached their highest value just before something got slow, and stayed there.

use serde::{Deserialize, Serialize};

use super::Confidence;
use super::hypotheses::{FullWords, Guess};
use super::incidents::{NAME_IN_TITLE, shorten};
use crate::{Clue, Incident, TimeWindow, Timestamp};

const MINUTE: i64 = 60_000;
/// It is looked at from so long before an incident to its end.
const LOOKS_BACK: i64 = 15 * MINUTE;
/// So near its highest value a metric is full.
const NEAR: f64 = 0.99;
/// For so long, and with so many values.
const LASTS: i64 = 30_000;
const VALUES: usize = 3;
/// It filled up at most so long before the incident.
const EARLIER: i64 = 5 * MINUTE;
/// In this time before that, it stayed under this share of its highest value.
const BEFORE: i64 = 3 * MINUTE;
const UNDER: f64 = 0.9;
/// In percent. With other users, a metric only follows them.
const SAME_USERS: u64 = 10;
/// The most suggestions for one incident.
const MOST: usize = 2;

/// One curve on the time of a run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub name: String,
    /// In order of time.
    pub points: Vec<(Timestamp, f64)>,
}

/// What was measured beside the results of a run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Beside {
    pub metrics: Vec<Metric>,
    /// How many users there were.
    pub users: Vec<(Timestamp, u64)>,
    /// What stands out in them.
    #[serde(default)]
    pub clues: Vec<Clue>,
}

struct Full<'a> {
    name: &'a str,
    highest: f64,
    since: i64,
    /// Between two values.
    step: i64,
}

/// The one that filled up last before the incident comes first.
pub(super) fn full_metrics(beside: &Beside, incident: &Incident, words: &FullWords) -> Vec<Guess> {
    let mut found: Vec<Full<'_>> = beside
        .metrics
        .iter()
        .filter_map(|metric| full(metric, &beside.users, incident.window))
        .collect();
    let begins = incident.window.start().as_millis();
    // Those that only filled up with it come last.
    found.sort_by_key(|it| ((begins - it.since) < it.step, begins - it.since));
    found.truncate(MOST);
    let guess = |it: Full<'_>| {
        let earlier = begins - it.since;
        let name = shorten(it.name, NAME_IN_TITLE);
        let is_earlier = earlier >= it.step;
        let seen = if is_earlier {
            &words.before
        } else {
            &words.at_once
        };
        let seen = seen
            .replace("{value}", &number(it.highest))
            .replace("{seconds}", &(earlier / 1_000).to_string())
            .replace("{name}", &name);
        let sure = if is_earlier {
            Confidence::Medium
        } else {
            Confidence::Low
        };
        Guess {
            title: words.title.replace("{name}", &name),
            seen,
            settles: words.settles.clone(),
            sure,
        }
    };
    found.into_iter().map(guess).collect()
}

fn full<'a>(
    metric: &'a Metric,
    users: &[(Timestamp, u64)],
    incident: TimeWindow,
) -> Option<Full<'a>> {
    let (begins, ends) = (incident.start().as_millis(), incident.end().as_millis());
    let from = begins - LOOKS_BACK;
    let values: Vec<(i64, f64)> = (metric.points.iter())
        .map(|(at, value)| (at.as_millis(), *value))
        .filter(|(at, _)| (from..=ends).contains(at))
        .collect();
    let highest = metric
        .points
        .iter()
        .map(|(_, value)| *value)
        .reduce(f64::max)?;
    if highest <= 0.0 {
        return None;
    }
    let mut steps: Vec<i64> = values.windows(2).map(|two| two[1].0 - two[0].0).collect();
    steps.sort_unstable();
    let step = *steps.get(steps.len() / 2)?;
    let is_full = |(_, value): &(i64, f64)| *value >= highest * NEAR;
    // The stretch that holds when the incident begins, or that begins with it.
    let stretch = values
        .chunk_by(|one, other| is_full(one) == is_full(other))
        .filter(|stretch| is_full(&stretch[0]))
        .find(|stretch| {
            let (first, last) = (stretch[0].0, stretch[stretch.len() - 1].0);
            first < begins + step && last + step > begins
        })?;
    let (since, last) = (stretch[0].0, stretch[stretch.len() - 1].0);
    if stretch.len() < VALUES || last - since < LASTS || begins - since > EARLIER {
        return None;
    }
    let earlier = since - BEFORE..since;
    let before: Vec<f64> = (values.iter())
        .filter(|(at, _)| earlier.contains(at))
        .map(|(_, value)| *value)
        .collect();
    let was_free = before.len() >= VALUES && before.iter().all(|it| *it < highest * UNDER);
    let of = |(at, users): &(Timestamp, u64)| (at.as_millis(), *users);
    let now = users.iter().map(of).rfind(|(at, _)| *at <= begins)?.1;
    let is_as_many = (users.iter().map(of))
        .filter(|(at, _)| earlier.contains(at))
        .all(|(_, then)| then.abs_diff(now) * 100 <= now * SAME_USERS);
    (was_free && is_as_many).then_some(Full {
        name: &metric.name,
        highest,
        since,
        step,
    })
}

/// With one digit after the point, and three that count when it is small, such as a share.
fn number(value: f64) -> String {
    let digits = if value < 10.0 {
        2 - value.log10().floor() as i32
    } else {
        1
    };
    let scale = 10_f64.powi(digits);
    let rounded = (value * scale).round() / scale;
    format!("{rounded}")
}

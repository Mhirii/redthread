//! The summary, and how the tests were done.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{
    Amount, AnalysisResult, LimitCheck, Limits, Measure, NodeId, Outcome, Ratio, SampleOf,
    Scenario, SlaVerdict,
};

use crate::facts::Facts;
use crate::findings::{by_time, title_of};
use crate::names::Names;
use crate::numbers::{allowed, beside, count, limit, metric, percent};
use crate::results::share;
use crate::runs::each_run;
use crate::words::{Words, fill};
use crate::{About, Cell, Column, Place, Section, Sentence, Table};

/// More names than this make a sentence nobody reads.
pub(crate) const MOST_NAMES: usize = 5;

pub(crate) fn summary(facts: &Facts, words: &Words) -> Section {
    let mut sentences: Vec<Sentence> = Vec::new();
    sentences.extend(ran(facts, words).map(|it| Sentence::measured(About::kind("ran"), it)));
    sentences.extend(verdict(facts, words));
    sentences.extend(each_run(facts, words));
    sentences.extend(causes(facts, words));
    Section {
        place: Place::Summary,
        heading: String::new(),
        sentences,
        tables: Vec::new(),
    }
}

fn ran(facts: &Facts, words: &Words) -> Option<String> {
    let lines = &words.report.written.summary;
    let windows: Vec<_> = facts.runs.iter().filter_map(|it| it.window()).collect();
    let first = windows.iter().map(|it| it.start()).min()?;
    let last = windows.iter().map(|it| it.end()).max()?;
    let clock = facts.clock();
    let (from, to) = (clock.day(first), clock.day(last));
    let tests = windows.len();
    let line = if from == to {
        lines.ran_on.of(tests)
    } else {
        lines.ran_between.of(tests)
    };
    let tests = tests.to_string();
    let values = [("count", tests.as_str()), ("date", &from)];
    Some(fill(
        line,
        &[&values[..], &[("from", &from), ("to", &to)]].concat(),
    ))
}

pub(crate) struct Broken {
    pub name: String,
    pub verdict: SlaVerdict,
}

/// What the limits come to, over all runs.
pub(crate) struct Judged {
    /// The tests that could be judged.
    pub tests: usize,
    /// How many requests and user actions have one.
    pub checked: usize,
    /// Those that broke one.
    pub names: Vec<String>,
    pub furthest: Option<Broken>,
}

/// Whether one is further over its limit than another. Without fractions, so nothing is rounded.
pub(crate) fn is_further(one: &SlaVerdict, other: &SlaVerdict) -> bool {
    let parts = |verdict: &SlaVerdict| {
        let number = |amount| match amount {
            Amount::Time { millis } => u128::from(millis.0),
            Amount::Share { ratio } => u128::from(ratio.millionths()),
            Amount::PerSecond { thousandths } => u128::from(thousandths),
        };
        (number(verdict.run.measured), number(allowed(verdict.limit)))
    };
    let ((value, most), (other, other_most)) = (parts(one), parts(other));
    match (most, other_most) {
        (0, 0) => value > other,
        _ => value * other_most > other * most,
    }
}

pub(crate) fn judged(facts: &Facts, words: &Words) -> Judged {
    let written = &words.report.written;
    let mut checked: BTreeSet<String> = BTreeSet::new();
    let mut names: Vec<String> = Vec::new();
    let mut furthest: Option<Broken> = None;
    let mut tests = 0;
    for run in facts.runs.iter().filter(|it| !it.is_spoiled()) {
        let Some(judged) = &run.result.judged else {
            continue;
        };
        let known = Names::of(&run.result);
        let mut is_judged = false;
        for verdict in &judged.verdicts.verdicts {
            let of = SampleOf::Element(verdict.element);
            let Some(name) = known.clear(&of, &written.results.within) else {
                continue;
            };
            let LimitCheck { outcome, .. } = verdict.run;
            if outcome == Outcome::TooFew {
                continue;
            }
            is_judged = true;
            checked.insert(name.clone());
            if outcome != Outcome::Broken {
                continue;
            }
            if !names.contains(&name) {
                names.push(name.clone());
            }
            if furthest
                .as_ref()
                .is_none_or(|it| is_further(verdict, &it.verdict))
            {
                let verdict = verdict.clone();
                furthest = Some(Broken { name, verdict });
            }
        }
        tests += usize::from(is_judged);
    }
    Judged {
        tests,
        checked: checked.len(),
        names,
        furthest,
    }
}

fn verdict(facts: &Facts, words: &Words) -> Vec<Sentence> {
    let written = &words.report.written;
    let lines = &written.summary;
    let Judged {
        tests,
        checked: all,
        names,
        furthest,
    } = judged(facts, words);
    if all == 0 {
        return Vec::new();
    }
    let count = all.to_string();
    let Some(Broken { name, verdict }) = furthest else {
        let text = fill(lines.kept.of(all), &[("count", &count)]);
        return vec![Sentence::measured(About::kind("limits"), text)];
    };
    let broken = names.len().to_string();
    let names = written.list.of(&names, MOST_NAMES);
    let values = [
        ("broken", broken.as_str()),
        ("count", &count),
        ("names", &names),
    ];
    let most = allowed(verdict.limit);
    let (value, most) = beside(verdict.run.measured, most, &written.amounts);
    let metric = metric(Measure::Limit(verdict.limit), &written.metrics);
    let furthest = [
        ("action", name.as_str()),
        ("metric", &metric),
        ("value", &value),
        ("limit", &most),
    ];
    // Not that all of it broke in each of them.
    let broke = if tests > 1 {
        &lines.broke_in_some
    } else {
        &lines.broke
    };
    vec![
        Sentence::measured(About::kind("limits"), fill(broke.of(all), &values)),
        Sentence::measured(About::kind("furthest"), fill(&lines.furthest, &furthest)),
    ]
}

fn causes(facts: &Facts, words: &Words) -> Option<Sentence> {
    let causes = by_time(facts.sight);
    if causes.is_empty() {
        return None;
    }
    let written = &words.report.written;
    let titles: Vec<String> = causes.iter().map(|it| title_of(it)).collect();
    let titles = written.list.of(&titles, usize::MAX);
    let count = causes.len().to_string();
    let values = [("count", count.as_str()), ("titles", &titles)];
    let rests_on: BTreeSet<NodeId> = causes.iter().map(|it| it.id).collect();
    Some(Sentence {
        text: fill(written.summary.causes.of(causes.len()), &values),
        rests_on,
        about: About::kind("causes"),
    })
}

pub(crate) fn how_we_tested(facts: &Facts, words: &Words) -> Section {
    let written = &words.report.written;
    let lines = &written.how;
    let clock = facts.clock();
    let mut sentences = Vec::new();
    let mut say = |about, text| sentences.push(Sentence::measured(about, text));
    if let Some(zone) = facts.zone.iana_name() {
        let zone = zone.replace('_', " ");
        say(About::kind("zone"), fill(&lines.zone, &[("zone", &zone)]));
    }
    for run in facts.runs {
        let Some(window) = run.window() else {
            continue;
        };
        let (start, end) = clock.minutes(window);
        let users = run.users();
        let line = match users {
            0 => &lines.ran_unknown,
            1 => &lines.ran_alone,
            _ => &lines.ran,
        };
        let values = [
            ("run", run.called(words)),
            ("date", clock.day(window.start())),
            ("start", start),
            ("end", end),
            ("users", count(users)),
        ];
        let values = values
            .each_ref()
            .map(|(name, value)| (*name, value.as_str()));
        say(About::run(run.id), fill(line, &values));
    }
    if let Some(limits) = facts.limits {
        let list = |limits: &Limits| {
            let limits = limits.list().into_iter();
            let limits = limits.map(|it| limit(it, &written.limits, &written.amounts));
            written.list.of(&limits.collect::<Vec<_>>(), usize::MAX)
        };
        let of_all = list(&limits.default);
        if !of_all.is_empty() {
            let text = fill(&lines.limits_of_all, &[("limits", &of_all)]);
            say(About::kind("limits"), text);
        }
        for (name, limits) in &limits.overrides {
            let own = list(limits);
            if !own.is_empty() {
                let values = [("name", name.as_str()), ("limits", &own)];
                let about = About::kind("limits").with(name);
                say(about, fill(&lines.limits_of_one, &values));
            }
        }
    }
    if !facts.runs.is_empty() {
        let version = facts.calculation.to_string();
        let text = fill(&lines.method, &[("version", &version)]);
        say(About::kind("method"), text);
    }
    // What was tested on. Only a person knows, so it is empty until one writes it.
    say(About::kind("environment"), String::new());
    Section {
        place: Place::HowWeTested,
        heading: String::new(),
        sentences,
        tables: scenarios(facts, words).into_iter().collect(),
    }
}

/// Of the users of a run, for each of its named scenarios. When the script says it for none, it is
/// measured, by the most users of each at one time. Planned and measured ones are never mixed.
fn shares_in(result: &AnalysisResult) -> BTreeMap<&str, Ratio> {
    let named = result.scenarios.iter();
    let named = named.filter_map(|it| Some((it.name.as_deref()?, it)));
    let named: Vec<(&str, &Scenario)> = named.collect();
    let planned = named
        .iter()
        .filter_map(|(name, it)| Some((*name, it.share?)));
    let planned: BTreeMap<_, _> = planned.collect();
    if !planned.is_empty() {
        return planned;
    }
    let most = |it: &Scenario| it.points.iter().filter_map(|it| it.users).max();
    // One that never ran had no users.
    let ran = named.iter().filter(|(_, it)| !it.rows.is_empty());
    let users = ran.map(|(name, it)| Some((*name, most(it)?)));
    // Without one of them, the sum is wrong.
    let users: Option<Vec<(&str, u64)>> = users.collect();
    let users = users.unwrap_or_default();
    let sum: u64 = users.iter().map(|it| it.1).sum();
    if sum == 0 {
        return BTreeMap::new();
    }
    let users = users.into_iter();
    users
        .map(|(name, users)| (name, share(users, sum)))
        .collect()
}

/// Each scenario as the newest run with it has it. The shares are those of one run, the newest that
/// has some, because only they add up.
fn scenarios(facts: &Facts, words: &Words) -> Option<Table> {
    let mut order: Vec<&str> = Vec::new();
    let mut newest: BTreeMap<&str, &Scenario> = BTreeMap::new();
    let mut shares = BTreeMap::new();
    for run in facts.runs {
        let own = shares_in(&run.result);
        if !own.is_empty() {
            shares = own;
        }
        for scenario in &run.result.scenarios {
            let Some(name) = scenario.name.as_deref() else {
                continue;
            };
            if newest.insert(name, scenario).is_none() {
                order.push(name);
            }
        }
    }
    let has_shares = !shares.is_empty();
    let row = |name: &&str| {
        let scenario = newest.get(name)?;
        let none = || words.report.results.none.clone();
        let share = shares.get(name).map(|it| format!("{}%", percent(*it)));
        let mut row = vec![Cell::plain(*name), Cell::plain(count(scenario.actions))];
        row.extend(has_shares.then(|| Cell::plain(share.unwrap_or_else(none))));
        Some(row)
    };
    let rows: Vec<_> = order.iter().filter_map(row).collect();
    let how = &words.report.how;
    let names = [&how.scenario, &words.report.written.how.actions, &how.share];
    let names = names.into_iter().take(if has_shares { 3 } else { 2 });
    let columns = names.enumerate().map(|(at, name)| Column {
        name: name.clone(),
        is_number: at > 0,
    });
    (!rows.is_empty()).then(|| Table {
        columns: columns.collect(),
        rows,
        note: None,
    })
}

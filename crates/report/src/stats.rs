//! The few numbers that stand first on the page.

use redthread_core::{Measure, Totals};

use crate::facts::{Facts, ReportRun};
use crate::numbers::{allowed, beside, count, metric, percent};
use crate::results::share;
use crate::summary::judged;
use crate::words::{Words, fill};

const MOST: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stat {
    pub value: String,
    pub name: String,
}

/// What the limits say, or what was tried when nobody set any.
pub fn stats(facts: &Facts, words: &Words) -> Vec<Stat> {
    let written = &words.report.written;
    let lines = &written.stats;
    let mut all = Vec::new();
    let judged = judged(facts, words);
    if judged.checked > 0 {
        let (broken, checked) = (judged.names.len().to_string(), judged.checked.to_string());
        all.push(Stat {
            value: fill(&lines.part, &[("part", &broken), ("all", &checked)]),
            name: lines.over.clone(),
        });
    }
    if let Some(furthest) = judged.furthest {
        let verdict = furthest.verdict;
        let most = allowed(verdict.limit);
        let (value, limit) = beside(verdict.run.measured, most, &written.amounts);
        let metric = metric(Measure::Limit(verdict.limit), &written.metrics);
        let values = [
            ("metric", metric.as_str()),
            ("action", &furthest.name),
            ("limit", &limit),
        ];
        let name = fill(&lines.furthest, &values);
        all.push(Stat { value, name });
    }
    let failed = facts.runs.iter().filter_map(|run| {
        let totals = whole(run)?;
        Some((share(totals.failures, totals.samples), run))
    });
    if let Some((most, run)) = failed.max_by_key(|(share, _)| *share) {
        all.push(Stat {
            value: format!("{}%", percent(most)),
            name: fill(&lines.failed, &[("run", &run.called(words))]),
        });
    }
    let phases = facts.runs.iter().flat_map(|it| &it.result.phases);
    let users = phases.map(|it| it.phase.users).max().unwrap_or_default();
    if users > 0 {
        all.push(Stat {
            value: count(users),
            name: lines.users.clone(),
        });
    }
    let tests = facts.runs.iter().filter(|it| it.window().is_some()).count();
    if tests > 0 {
        all.push(Stat {
            value: tests.to_string(),
            name: lines.tests.clone(),
        });
    }
    all.truncate(MOST);
    all
}

fn whole(run: &ReportRun) -> Option<&Totals> {
    let scenarios = &run.result.scenarios;
    let whole = scenarios.iter().find(|it| it.name.is_none());
    whole.or(scenarios.first())?.all.as_ref()
}

//! How each run went, and what changed from one to the next.

use std::collections::BTreeMap;

use redthread_core::{Amount, Outcome, Ratio, SampleKind, SampleOf};

use crate::capacity::capacity;
use crate::facts::{Facts, ReportRun};
use crate::names::Names;
use crate::numbers::{amount, beside, count};
use crate::results::share;
use crate::verdict::Verdict;
use crate::words::{Direction, Words, fill};
use crate::{About, Sentence};

/// How many broke a limit, of everything that has one, as the summary counts them.
struct Checked {
    are_actions: bool,
    all: usize,
    broken: usize,
}

struct Went<'a> {
    run: &'a ReportRun,
    verdict: Verdict,
    failed: Option<Ratio>,
    /// `None` too when the load generator had problems. Then it says nothing about the application.
    checked: Option<Checked>,
    users: u64,
}

/// Of its requests. A user action fails with its request, so it doesn't count again.
pub(crate) fn failed(run: &ReportRun) -> Option<Ratio> {
    let requests = run.result.figures.iter();
    let requests = requests.filter(|it| it.kind == SampleKind::Request);
    let (samples, failures) = requests.fold((0_u64, 0_u64), |(samples, failures), it| {
        (samples + it.samples, failures + it.failures)
    });
    (samples > 0).then(|| share(failures, samples))
}

/// Of its user actions, as the first row of its table has it.
fn failed_actions(run: &ReportRun) -> Option<Ratio> {
    let scenarios = &run.result.scenarios;
    let whole = scenarios.iter().find(|it| it.name.is_none());
    let whole = whole.or(match scenarios.as_slice() {
        [only] => Some(only),
        _ => None,
    })?;
    let has_actions = whole
        .rows
        .iter()
        .any(|it| it.kind == SampleKind::UserAction);
    let all = whole.all.as_ref().filter(|_| has_actions)?;
    Some(share(all.failures, all.samples))
}

fn checked(run: &ReportRun, words: &Words) -> Option<Checked> {
    let names = Names::of(&run.result);
    let are_actions = names.has_actions();
    let within = &words.report.written.results.within;
    let mut broken: BTreeMap<String, bool> = BTreeMap::new();
    for verdict in &run.result.judged.as_ref()?.verdicts.verdicts {
        let of = SampleOf::Element(verdict.element);
        let outcome = verdict.run.outcome;
        if outcome == Outcome::TooFew {
            continue;
        }
        if let Some(name) = names.clear(&of, within) {
            *broken.entry(name).or_default() |= outcome == Outcome::Broken;
        }
    }
    (!broken.is_empty()).then(|| Checked {
        are_actions,
        all: broken.len(),
        broken: broken.values().filter(|it| **it).count(),
    })
}

pub(crate) fn each_run(facts: &Facts, words: &Words) -> Vec<Sentence> {
    let all = facts.runs.iter().map(|run| Went {
        run,
        failed: failed(run),
        verdict: Verdict::of(run, facts),
        checked: checked(run, words).filter(|_| !run.is_spoiled()),
        users: run.users(),
    });
    let all: Vec<Went> = all.filter(|it| !it.run.result.figures.is_empty()).collect();
    let went = all
        .iter()
        .flat_map(|it| [Some(it.sentence(words)), capacity(it.run, words)]);
    let mut sentences: Vec<Sentence> = went.flatten().collect();
    let next = all.windows(2).filter_map(|pair| match pair {
        [before, after] => changed(before, after, words),
        _ => None,
    });
    sentences.extend(next);
    sentences
}

impl Went<'_> {
    fn sentence(&self, words: &Words) -> Sentence {
        let written = &words.report.written;
        let lines = &written.runs;
        let failed = self.failed.map(|ratio| {
            let shown = |ratio| amount(Amount::Share { ratio }, &written.amounts);
            let failed = shown(ratio);
            let actions = failed_actions(self.run);
            // Both at zero say nothing more.
            match actions.filter(|it| ratio.millionths() > 0 || it.millionths() > 0) {
                Some(actions) => {
                    let values = [("failed", &*failed), ("actions", &shown(actions))];
                    fill(&lines.failed_both, &values)
                }
                None => fill(&lines.failed, &[("failed", &failed)]),
            }
        });
        let checked = self.checked.as_ref().map(|it| {
            let line = match (it.are_actions, it.broken) {
                (true, 0) => &lines.kept,
                (true, _) => &lines.broke,
                (false, 0) => &lines.kept_requests,
                (false, _) => &lines.broke_requests,
            };
            let (broken, all) = (it.broken.to_string(), it.all.to_string());
            fill(line.of(it.all), &[("broken", &broken), ("count", &all)])
        });
        let parts: Vec<String> = checked.into_iter().chain(failed).collect();
        let verdict = self.verdict.words(words);
        let mut says = vec![fill(
            &lines.went,
            &[("run", &self.run.called(words)), ("verdict", verdict)],
        )];
        match parts.as_slice() {
            [] => {}
            [one] => says.push(format!("{one}.")),
            [first, second, ..] => {
                says.push(fill(&lines.both, &[("first", first), ("second", second)]));
            }
        }
        says.extend(self.verdict.means(self.run, words));
        let about = About::kind("went").with(self.run.id);
        Sentence::measured(about, says.join(" "))
    }
}

/// `None` when nothing of it changed.
fn changed(before: &Went, after: &Went, words: &Words) -> Option<Sentence> {
    let written = &words.report.written;
    let lines = &written.runs;
    let mut parts = Vec::new();
    let mut tell = |line: &Direction, is_less: bool, (from, to): (String, String)| {
        let line = if is_less { &line.fell } else { &line.rose };
        parts.push(fill(line, &[("before", &from), ("after", &to)]));
    };
    if let (Some(from), Some(to)) = (before.failed, after.failed)
        && from != to
    {
        let shown = [from, to].map(|ratio| Amount::Share { ratio });
        let shown = beside(shown[0], shown[1], &written.amounts);
        tell(&lines.failed_requests, to < from, shown);
    }
    if let (Some(from), Some(to)) = (&before.checked, &after.checked)
        && from.are_actions == to.are_actions
        && from.broken != to.broken
    {
        let line = if to.are_actions {
            &lines.actions_over
        } else {
            &lines.requests_over
        };
        let shown = (from.broken.to_string(), to.broken.to_string());
        tell(line, to.broken < from.broken, shown);
    }
    let (from, to) = (before.users, after.users);
    // 0 when the results don't say.
    if from != to && from > 0 && to > 0 {
        tell(&lines.users, to < from, (count(from), count(to)));
    }
    if parts.is_empty() {
        return None;
    }
    let values = [
        ("before", before.run.called(words)),
        ("after", after.run.called(words)),
        ("what", written.list.of(&parts, usize::MAX)),
    ];
    let values = values.each_ref().map(|(name, it)| (*name, it.as_str()));
    let about = About::kind("changed")
        .with(before.run.id)
        .with(after.run.id);
    Some(Sentence::measured(about, fill(&lines.changed, &values)))
}

//! Whether a run met its limits, in words, and what that means for the question of its kind.

use redthread_core::{Capacity, HowItBroke, Limit, Limits, Outcome, RunKind};

use crate::facts::{Facts, ReportRun};
use crate::numbers::count;
use crate::words::{Words, fill};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    LoadGenerator,
    WithoutLimits,
    TooFewSamples,
    Unchecked,
    NotMet,
    /// Only the whole test, as with a slow ramp-up. The highest load kept them.
    NotMetOverall,
    /// At some load, a limit broke.
    NotAtEveryLoad,
    /// At some load, something was slow, failing, or got slower.
    MetOverall,
    /// Not all could be checked.
    MetAsFar,
    Met,
}

impl Verdict {
    /// The first that fits.
    pub fn of(run: &ReportRun, facts: &Facts) -> Self {
        let has_none = |it: &Limits| it.list().is_empty();
        let has_limits = facts
            .limits
            .is_some_and(|it| !has_none(&it.default) || !it.overrides.values().all(has_none));
        if run.is_spoiled() {
            return Self::LoadGenerator;
        }
        if !has_limits {
            return Self::WithoutLimits;
        }
        let Some(judged) = &run.result.judged else {
            return Self::Unchecked;
        };
        let verdicts = &judged.verdicts;
        let has = |outcome| verdicts.verdicts.iter().any(|it| it.run.outcome == outcome);
        let capacity = run.result.capacity.as_ref();
        if has(Outcome::Broken) {
            return match capacity {
                Some(Capacity::AtLeast { .. }) => Self::NotMetOverall,
                _ => Self::NotMet,
            };
        }
        if !has(Outcome::Kept) {
            return if has(Outcome::TooFew) {
                Self::TooFewSamples
            } else {
                Self::Unchecked
            };
        }
        if let Some(Capacity::UpTo { broke, .. } | Capacity::NotAt { broke, .. }) = capacity {
            return match broke.how {
                HowItBroke::OverLimit => Self::NotAtEveryLoad,
                HowItBroke::UntilTheEnd | HowItBroke::Drift => Self::MetOverall,
            };
        }
        let is_missing = !verdicts.without_samples.is_empty() || !verdicts.unknown.is_empty();
        if has(Outcome::TooFew) || is_missing {
            Self::MetAsFar
        } else {
            Self::Met
        }
    }

    pub const fn cannot_be_judged(self) -> bool {
        matches!(
            self,
            Self::LoadGenerator | Self::TooFewSamples | Self::Unchecked
        )
    }

    pub fn words(self, words: &Words) -> &str {
        let lines = &words.report.written.runs.verdict;
        match self {
            Self::LoadGenerator => &lines.load_generator,
            Self::WithoutLimits => &lines.no_limits,
            Self::TooFewSamples => &lines.too_few_samples,
            Self::Unchecked => &lines.unchecked,
            Self::NotMet => &lines.not_met,
            Self::NotMetOverall => &lines.not_met_overall,
            Self::NotAtEveryLoad => &lines.not_at_every_load,
            Self::MetOverall => &lines.met_overall,
            Self::MetAsFar => &lines.met_as_far,
            Self::Met => &lines.met,
        }
    }

    /// As a sentence of its own.
    pub fn alone(self, words: &Words) -> String {
        let mut letters = self.words(words).chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        let mut text: String = first.collect();
        text.extend(letters);
        text.push('.');
        text
    }

    /// Most say nothing more. How much the run takes comes after it.
    pub fn means(self, run: &ReportRun, words: &Words) -> Option<String> {
        let lines = &words.report.written.runs.means;
        let with = |line: &str, users: u64| {
            let line_of = &words.results.capacity.users;
            let line_of = line_of.of(usize::try_from(users).unwrap_or(usize::MAX));
            let users = fill(line_of, &[("count", &count(users))]);
            fill(line, &[("users", &users)])
        };
        match (run.kind?, self, run.result.capacity.as_ref()) {
            (
                RunKind::Load,
                Self::Met,
                Some(Capacity::AtLeast {
                    kept,
                    is_highest: true,
                }),
            ) if kept.unchecked == 0 && knows_failures(run) => {
                Some(with(&lines.handled, kept.users))
            }
            (
                RunKind::Load,
                Self::NotMet,
                Some(Capacity::UpTo { broke, .. } | Capacity::NotAt { broke, .. }),
            ) if broke.how == HowItBroke::OverLimit => Some(with(&lines.not_handled, broke.users)),
            (RunKind::Baseline, Self::NotMet, _) => Some(lines.baseline.clone()),
            _ => None,
        }
    }
}

/// Whether nothing failed, or a limit says how much may. A run that fails quickly keeps every limit
/// for times.
fn knows_failures(run: &ReportRun) -> bool {
    let mut verdicts = run
        .result
        .judged
        .iter()
        .flat_map(|it| &it.verdicts.verdicts);
    let is_checked = verdicts
        .any(|it| matches!(it.limit, Limit::ErrorRate(_)) && it.run.outcome != Outcome::TooFew);
    // Results can have user actions only.
    let has_failed = run.result.figures.iter().any(|it| it.failures > 0);
    is_checked || !has_failed
}

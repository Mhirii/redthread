//! What the page of a run says at first sight: how it went, and whether its numbers can be used.
//! The rules are those of `trustOf.ts` and `runSays.ts`.

use std::collections::BTreeSet;

use redthread_core::{
    AnalysisResult, GroupedBy, LoadProblemKind, LogReport, Outcome, ReadOutcome, ReadingState,
    RunLoad, Seen, SharedBy,
};
use redthread_service::{File, load_generator_decides};
use serde_json::{Value, json};

/// Below this share of the planned users, in percent, the test was another one.
const TOO_FEW_USERS: u64 = 90;
const FAR_TOO_FEW: u64 = 50;
/// In millionths of the time. Users who wait less than this nearly never pause.
const NO_PAUSES: u32 = 50_000;

fn logs(files: &[File]) -> impl Iterator<Item = &LogReport> {
    let counting = files
        .iter()
        .filter(|file| !file.left_out && file.reading == Some(ReadingState::Read));
    counting.filter_map(|file| match &file.outcome {
        Some(ReadOutcome::Log(log)) => Some(log),
        _ => None,
    })
}

/// So much went wrong with the load generator that the numbers say nothing about the application.
pub(crate) fn load_generator_spoils(result: &AnalysisResult, files: &[File]) -> bool {
    let mut problems = logs(files).flat_map(|log| &log.problems);
    result.own_failures_decide || problems.any(|it| load_generator_decides(it.kind, result))
}

/// Whether the numbers can be used, and why not. It is about the test, never the application.
pub(crate) fn trust(result: &AnalysisResult, files: &[File]) -> Value {
    let (mut strong, mut weak) = (Vec::new(), Vec::new());
    let mut doubt = |is_strong: bool, why: String| {
        let list = if is_strong { &mut strong } else { &mut weak };
        list.push(why);
    };
    if result.own_failures > 0 {
        doubt(
            result.own_failures_decide,
            format!(
                "{} failures come from the load generator itself. They never reached the server.",
                result.own_failures
            ),
        );
    }
    let mut seen = BTreeSet::new();
    for problem in logs(files).flat_map(|log| &log.problems) {
        let what = match problem.kind {
            LoadProblemKind::OutOfMemory => "The load generator ran out of memory.",
            LoadProblemKind::OutOfPorts => "The load generator ran out of ports or open files.",
            LoadProblemKind::LostRemote => "A remote load generator was lost.",
        };
        if seen.insert(what) {
            doubt(
                load_generator_decides(problem.kind, result),
                what.to_owned(),
            );
        }
    }
    let alone = result.clues.iter().filter_map(|clue| match &clue.seen {
        Seen::Shared {
            by: SharedBy::LoadGenerator { name },
            ..
        } => Some(name),
        _ => None,
    });
    for name in alone.collect::<BTreeSet<_>>() {
        doubt(
            false,
            format!("{name} stands out from the other load generators, so it may be slow itself."),
        );
    }
    let mut notes = Vec::new();
    if let Some(load) = &result.load {
        of_load(load, &mut doubt, &mut notes);
    }
    let too_few = result.judged.iter().flat_map(|it| &it.verdicts.verdicts);
    let too_few = too_few.filter(|it| it.run.outcome == Outcome::TooFew);
    let too_few = too_few.map(|it| it.element).collect::<BTreeSet<_>>().len();
    if too_few > 0 {
        doubt(
            false,
            format!("{too_few} actions have too few requests to judge all of their limits."),
        );
    }
    if result.grouped_by == GroupedBy::Label {
        doubt(
            false,
            "Without a script, names and load are guessed.".to_owned(),
        );
    }
    let mut not_checked = Vec::new();
    if logs(files).next().is_none() {
        not_checked.push("The load generator itself, because there is no JMeter log.");
    }
    match &result.load {
        None => not_checked.push("Users and pauses, because the results don't say enough."),
        Some(load) => {
            if load.planned.is_none() {
                not_checked.push("Whether all planned users ran, because the plan isn't known.");
            }
            if load.without_request.is_none() {
                not_checked.push("The pauses of the users, because the results don't show them.");
            }
        }
    }
    let rely = match (strong.is_empty(), weak.is_empty()) {
        (false, _) => "no",
        (true, false) => "with_care",
        (true, true) => "yes",
    };
    strong.append(&mut weak);
    json!({ "rely": rely, "reasons": strong, "notes": notes, "not_checked": not_checked })
}

fn of_load(load: &RunLoad, doubt: &mut impl FnMut(bool, String), notes: &mut Vec<String>) {
    let most = load.most_users;
    match load.planned {
        Some(planned) if planned.by_property => notes.push(format!(
            "The script plans {} users unless a property says otherwise, and {most} ran.",
            planned.users
        )),
        Some(planned) if most * 100 < planned.users * TOO_FEW_USERS => doubt(
            most * 100 < planned.users * FAR_TOO_FEW,
            format!(
                "Only {most} of {} planned users ran, so the application may do worse under the \
                 full load.",
                planned.users
            ),
        ),
        _ => {}
    }
    if load
        .without_request
        .is_some_and(|it| it.millionths() < NO_PAUSES)
    {
        doubt(
            false,
            "Users seem to make almost no pauses, so they send far more than real people."
                .to_owned(),
        );
    }
    if load.counted_once {
        notes.push(format!(
            "The file seems to hold the total of {} load generators already, so users were \
             counted once.",
            load.generators
        ));
    }
}

/// How the run went, in a sentence. It never sounds like a pass when nothing was checked.
pub(crate) fn verdict(
    result: &AnalysisResult,
    name: impl Fn(redthread_core::ElementId) -> String,
) -> String {
    if result.grouped_by == GroupedBy::Label {
        return "Without a script, nothing was held against the limits.".to_owned();
    }
    let Some(judged) = &result.judged else {
        return "There are no confirmed limits, so nobody can say whether it passed.".to_owned();
    };
    let verdicts = &judged.verdicts;
    let with = |wanted: Outcome| {
        let found = verdicts.verdicts.iter();
        let found = found.filter(move |it| it.run.outcome == wanted);
        found.count()
    };
    let look = match judged.detected.incidents.len() {
        0 => String::new(),
        1 => " There is 1 incident to look at.".to_owned(),
        count => format!(" There are {count} incidents to look at."),
    };
    let over = verdicts.verdicts.iter();
    let over = over.filter(|it| it.run.outcome == Outcome::Broken);
    let over: Vec<_> = distinct(over.map(|it| it.element));
    if !over.is_empty() {
        let names = listed(&over, name);
        return format!("Over a limit when the whole run is counted: {names}.{look}");
    }
    for (place, phase) in result.phases.iter().enumerate() {
        let broken = verdicts.verdicts.iter().filter(|it| {
            let check = it.phases.get(place).copied().flatten();
            check.is_some_and(|check| check.outcome == Outcome::Broken)
        });
        let broken = distinct(broken.map(|it| it.element));
        if !broken.is_empty() {
            let kind = json!(phase.phase.kind);
            let kind = kind.as_str().unwrap_or("phase").replace('_', " ");
            let names = listed(&broken, name);
            return format!(
                "The whole run keeps its limits, but in the {kind}, number {}, these are over \
                 one: {names}.{look}",
                place + 1
            );
        }
    }
    let kept = with(Outcome::Kept);
    if kept == 0 {
        return format!("No limit could be checked.{look}");
    }
    let is_partial = with(Outcome::TooFew) > 0
        || !verdicts.without_samples.is_empty()
        || !verdicts.unknown.is_empty();
    let which = if is_partial {
        "The limits that could be checked are kept."
    } else {
        "All limits are kept."
    };
    format!("{which}{look}")
}

/// In the order they come.
fn distinct<T: Ord + Copy>(all: impl Iterator<Item = T>) -> Vec<T> {
    let mut seen = BTreeSet::new();
    all.filter(|one| seen.insert(*one)).collect()
}

fn listed<T: Copy>(all: &[T], name: impl Fn(T) -> String) -> String {
    const MOST: usize = 5;
    let names: Vec<_> = all.iter().take(MOST).map(|one| name(*one)).collect();
    let names = names.join("; ");
    match all.len().saturating_sub(MOST) {
        0 => names,
        more => format!("{names}; and {more} more"),
    }
}

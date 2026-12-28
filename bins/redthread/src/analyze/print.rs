//! What a run shows, as plain text.

use std::collections::HashMap;
use std::path::Path;

use jiff::tz::TimeZone;
use redthread_analysis::FileRead;
use redthread_core::{
    Amount, ElementId, Limit, LimitCheck, Millis, Outcome, Phase, PhaseKind, PhaseSource,
    SlaVerdict, TimeWindow, Timestamp,
};
use redthread_ingest::jtl::Column;
use redthread_script::{ProblemKind, Reason, Script};

use super::{Findings, name_of};

/// Labels that are listed by name.
const LISTED: usize = 10;

pub(super) fn text(findings: &Findings, zone: &TimeZone) -> String {
    let names = names(&findings.script);
    let mut lines = vec![format!("Run {}", findings.files.name)];
    lines.extend(read(findings, zone));
    for (title, section) in [
        ("Phases", phases(findings, zone)),
        ("Broken limits", limits(findings, &names, is_broken)),
        (
            "Limits that only a phase breaks",
            limits(findings, &names, is_broken_in_a_phase),
        ),
        ("Limits that hold", kept(findings, &names)),
        ("Not tested", not_tested(findings, &names)),
        ("Guessed", guessed(findings, &names)),
    ] {
        if !section.is_empty() {
            lines.push(String::new());
            lines.push(title.to_owned());
            lines.extend(section);
        }
    }
    lines.push("\n".to_owned());
    lines.join("\n")
}

/// Each element by its names from the thread group down.
fn names(script: &Script) -> HashMap<ElementId, String> {
    let mut names: HashMap<ElementId, String> = HashMap::new();
    // What is around an element comes before it.
    for one in &script.elements {
        let around = one.parent.and_then(|parent| names.get(&parent));
        let name = match around {
            Some(around) => format!("{around} > {}", one.name),
            None => one.name.clone(),
        };
        names.insert(one.id, name);
    }
    names
}

fn read(findings: &Findings, zone: &TimeZone) -> Vec<String> {
    let mut lines = vec![format!("  Script: {}", name_of(&findings.script_file))];
    for (path, file) in findings.files.results.iter().zip(&findings.read) {
        lines.push(results(path, file));
        lines.extend(missing(file));
    }
    if findings.read.len() > 1 {
        lines.push("  The active threads of these files are added up.".to_owned());
    }
    if findings.apart {
        lines.push(
            "  These files don't overlap in time. If they are several runs, name each with --run."
                .to_owned(),
        );
    }
    if findings.read.iter().any(|file| file.summary.zone_guessed) {
        lines.push(
            "  The results don't say their timezone, so they were read as UTC. Set it with --timezone."
                .to_owned(),
        );
    }
    lines.push(match findings.span {
        Some(span) => {
            let start = at(span.start(), zone).strftime("%-d %b %Y, %H:%M:%S");
            let end = at(span.end(), zone).strftime("%H:%M:%S %Z");
            format!("  Time: {start} to {end}, {}", length(span))
        }
        None => "  There is not a single row in it.".to_owned(),
    });
    lines
}

/// What can't be said without some columns, and how to get them.
fn missing(file: &FileRead) -> Vec<String> {
    use Column::{AllThreads, DataType, GroupThreads, Message, Thread};
    let matters = |column: &&Column| {
        matches!(
            column,
            Thread | GroupThreads | AllThreads | Message | DataType
        )
    };
    let missing = file.summary.missing.iter().filter(matters);
    let lines = missing.filter_map(|column| {
        let without = column.turns_off()?;
        let setting = column.setting();
        Some(format!(
            "    Without {column}, this is off: {without}. JMeter writes it with {setting}=true"
        ))
    });
    lines.collect()
}

fn results(path: &Path, file: &FileRead) -> String {
    let summary = &file.summary;
    let mut line = format!(
        "  Results: {}, {} rows",
        name_of(path),
        number(summary.rows)
    );
    if summary.nested > 0 {
        line += &format!(", {} nested ones not counted", number(summary.nested));
    }
    if summary.broken > 0 {
        line += &format!(", {} broken lines left out", number(summary.broken));
    }
    if summary.cut_off {
        line += ", cut off at the end";
    }
    line
}

fn phases(findings: &Findings, zone: &TimeZone) -> Vec<String> {
    let phases = &findings.phases;
    if phases.phases.is_empty() {
        return Vec::new();
    }
    let source = match phases.source {
        PhaseSource::Plan => "From the load in the script.",
        PhaseSource::OffPlan => {
            "From the active threads, because the test ran differently than its script says."
        }
        PhaseSource::Threads => {
            "From the active threads, because the script doesn't say how the load changes."
        }
        PhaseSource::Unknown => {
            "Neither the script nor the results say how the load changed, so the whole run counts as one phase."
        }
    };
    let mut lines = vec![format!("  {source}")];
    lines.extend(phases.phases.iter().map(|phase| {
        let time = |time| at(time, zone).strftime("%H:%M:%S");
        let (start, end) = (time(phase.window.start()), time(phase.window.end()));
        format!("  {start} to {end}  {}, {}", kind(phase.kind), users(phase))
    }));
    lines
}

fn kind(kind: PhaseKind) -> &'static str {
    match kind {
        PhaseKind::RampUp => "ramp-up",
        PhaseKind::Steady => "steady load",
        PhaseKind::Step => "step",
        PhaseKind::Climb => "climb",
        PhaseKind::RampDown => "ramp-down",
    }
}

fn users(phase: &Phase) -> String {
    let users = match phase.users {
        0 => return "users unknown".to_owned(),
        1 => "1 user".to_owned(),
        users => format!("{} users", number(users)),
    };
    match phase.kind {
        PhaseKind::Steady | PhaseKind::Step => users,
        PhaseKind::RampUp | PhaseKind::Climb | PhaseKind::RampDown => format!("up to {users}"),
    }
}

fn is_broken(verdict: &SlaVerdict) -> bool {
    verdict.run.outcome == Outcome::Broken
}

fn is_broken_in_a_phase(verdict: &SlaVerdict) -> bool {
    let mut phases = verdict.phases.iter().flatten();
    !is_broken(verdict) && phases.any(|check| check.outcome == Outcome::Broken)
}

/// Each with its phases.
fn limits(
    findings: &Findings,
    names: &HashMap<ElementId, String>,
    wanted: fn(&SlaVerdict) -> bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut last = None;
    let verdicts = findings.verdicts.verdicts.iter();
    for verdict in verdicts.filter(|verdict| wanted(verdict)) {
        if last.replace(verdict.element) != Some(verdict.element) {
            lines.push(format!("  {}", names[&verdict.element]));
        }
        let (metric, limit) = metric(verdict.limit);
        let result = |check| result(check, verdict.limit);
        lines.push(format!(
            "    {metric}, limit {limit}: {}",
            result(&verdict.run)
        ));
        for (phase, check) in findings.phases.phases.iter().zip(&verdict.phases) {
            let result = check.as_ref().map_or("no samples".to_owned(), result);
            let users = users(phase);
            lines.push(format!("      {}, {users}: {result}", kind(phase.kind)));
        }
    }
    lines
}

/// One line for each element.
fn kept(findings: &Findings, names: &HashMap<ElementId, String>) -> Vec<String> {
    let is_kept = |verdict: &&SlaVerdict| {
        verdict.run.outcome == Outcome::Kept && !is_broken_in_a_phase(verdict)
    };
    let kept: Vec<&SlaVerdict> = (findings.verdicts.verdicts.iter().filter(is_kept)).collect();
    let of_one = kept.chunk_by(|one, other| one.element == other.element);
    let lines = of_one.map(|limits| {
        let name = &names[&limits[0].element];
        let limits = limits.iter().map(|verdict| {
            let (metric, limit) = metric(verdict.limit);
            format!("{metric} {} of {limit}", amount(verdict.run.measured))
        });
        let limits: Vec<String> = limits.collect();
        format!("  {name}: {}", limits.join(", "))
    });
    lines.collect()
}

fn metric(limit: Limit) -> (String, String) {
    let time = |millis| amount(Amount::Time { millis });
    match limit {
        Limit::Average(limit) => ("average".to_owned(), time(limit)),
        Limit::Percentile(percentile, limit) => (format!("p{}", percentile.percent()), time(limit)),
        Limit::ErrorRate(ratio) => ("errors".to_owned(), amount(Amount::Share { ratio })),
    }
}

fn result(check: &LimitCheck, limit: Limit) -> String {
    let measured = amount(check.measured);
    match check.outcome {
        Outcome::Kept => format!("passes with {measured}"),
        // The difference is too small to be seen in the number.
        Outcome::Broken if measured == metric(limit).1 => {
            format!("fails with just over {measured}")
        }
        Outcome::Broken => format!("fails with {measured}"),
        Outcome::TooFew => too_few(check.samples),
    }
}

fn too_few(samples: u64) -> String {
    match samples {
        1 => "too few to say, 1 sample".to_owned(),
        samples => format!("too few to say, {samples} samples"),
    }
}

/// What nobody can judge, and why.
fn not_tested(findings: &Findings, names: &HashMap<ElementId, String>) -> Vec<String> {
    let mut lines = Vec::new();
    let verdicts = &findings.verdicts;
    for element in &verdicts.without_samples {
        lines.push(format!("  {}: not in the results", names[element]));
    }
    let mut last = None;
    for verdict in &verdicts.verdicts {
        let is_new = last.replace(verdict.element) != Some(verdict.element);
        if is_new && verdict.run.outcome == Outcome::TooFew {
            let few = too_few(verdict.run.samples);
            lines.push(format!("  {}: {few}", names[&verdict.element]));
        }
    }
    for name in &verdicts.unknown {
        let mut line = format!(
            "  The limits for \"{name}\": no user action or request that runs in the script has this name"
        );
        if name.contains(" > ") {
            line += ". Write only the last part, without what is around it";
        }
        lines.push(line);
    }
    let without_shape = findings
        .script
        .load
        .iter()
        .filter(|load| load.shape.is_none());
    lines.extend(without_shape.map(|load| {
        let name = &names[&load.element];
        format!("  The planned load of {name}: this kind of thread group isn't known")
    }));
    for problem in &findings.script.problems {
        let name = &names[&problem.element];
        let why = match problem.kind {
            ProblemKind::MissingFile => {
                let file = problem.file.as_deref().unwrap_or("a file");
                format!("it includes {file}, which isn't there. Put it next to the main script")
            }
            ProblemKind::NoFragment => {
                "the file it includes has no test fragment, so JMeter runs nothing".to_owned()
            }
            ProblemKind::MissingModule => "it points to something that isn't there".to_owned(),
            // It only matters for dependencies.
            ProblemKind::UnknownVariable => continue,
        };
        lines.push(format!("  {name}: {why}"));
    }
    lines.extend(unmatched(&findings.read));
    lines
}

/// Rows of the results that no element of the script has, by label.
fn unmatched(files: &[FileRead]) -> Vec<String> {
    let mut labels: Vec<(&str, Reason, u64)> = Vec::new();
    for one in files.iter().flat_map(|file| &file.labels.unmatched_labels) {
        let same = |(label, reason, _): &&mut (&str, Reason, u64)| {
            (*label, *reason) == (one.label.as_str(), one.reason)
        };
        match labels.iter_mut().find(same) {
            Some((_, _, rows)) => *rows += one.rows,
            None => labels.push((&one.label, one.reason, one.rows)),
        }
    }
    labels.sort_by_key(|(_, _, rows)| std::cmp::Reverse(*rows));
    let listed = labels.iter().take(LISTED).map(|(label, reason, rows)| {
        let why = match reason {
            Reason::UnknownGroup => "no thread group of the script has the name of their threads",
            Reason::OtherGroup => "this name is only in another thread group",
            Reason::Disabled => "it is switched off in the script",
            Reason::OtherKind => "a request has the name of a user action, or the reverse",
            Reason::UnknownName => "nothing in the script has this name",
            Reason::TooMuchWork => "the script takes too long to compare with each label",
        };
        format!("  {} rows of \"{label}\": {why}", number(*rows))
    });
    let mut lines: Vec<String> = listed.collect();
    let all: u64 = files.iter().map(|file| file.labels.unmatched).sum();
    let shown: u64 = labels.iter().take(LISTED).map(|(_, _, rows)| rows).sum();
    if all > shown {
        lines.push(format!("  {} rows of other labels", number(all - shown)));
    }
    lines
}

/// Rows whose element is likely, but not sure.
fn guessed(findings: &Findings, names: &HashMap<ElementId, String>) -> Vec<String> {
    let mut guesses: Vec<(&str, ElementId, u64)> = Vec::new();
    for one in findings.read.iter().flat_map(|file| &file.labels.guesses) {
        let same = |(label, element, _): &&mut (&str, ElementId, u64)| {
            (*label, *element) == (one.label.as_str(), one.element)
        };
        match guesses.iter_mut().find(same) {
            Some((_, _, rows)) => *rows += one.rows,
            None => guesses.push((&one.label, one.element, one.rows)),
        }
    }
    guesses.sort_by_key(|(_, _, rows)| std::cmp::Reverse(*rows));
    let listed = guesses.iter().take(LISTED).map(|(label, element, rows)| {
        let name = &names[element];
        format!(
            "  {} rows of \"{label}\" are taken for {name}",
            number(*rows)
        )
    });
    let mut lines: Vec<String> = listed.collect();
    let all: u64 = findings.read.iter().map(|file| file.labels.guessed).sum();
    let shown: u64 = guesses.iter().take(LISTED).map(|(_, _, rows)| rows).sum();
    if all > shown {
        lines.push(format!("  {} rows of other labels", number(all - shown)));
    }
    lines
}

fn at(time: Timestamp, zone: &TimeZone) -> jiff::ZonedDateTime {
    let time = jiff::Timestamp::from_millisecond(time.as_millis());
    time.unwrap_or_default().to_zoned_datetime(zone.clone())
}

fn length(span: TimeWindow) -> String {
    let millis = span.end().as_millis() - span.start().as_millis();
    let seconds = u64::try_from(millis).unwrap_or(0).div_ceil(1_000);
    let (hours, minutes, seconds) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    let parts = [(hours, "h"), (minutes, "min"), (seconds, "s")];
    let parts = parts.iter().filter(|(count, _)| *count > 0);
    let parts: Vec<String> = parts
        .map(|(count, unit)| format!("{count} {unit}"))
        .collect();
    parts.join(" ")
}

fn amount(amount: Amount) -> String {
    match amount {
        Amount::Time {
            millis: Millis(millis @ 0..1_000),
        } => format!("{millis} ms"),
        Amount::Time {
            millis: Millis(millis),
        } => format!("{} s", decimals(millis, 1_000)),
        // Of 1%, so 10,000 millionths.
        Amount::Share { ratio } => format!("{}%", decimals(ratio.millionths().into(), 10_000)),
        Amount::PerSecond { thousandths } => format!("{} per s", decimals(thousandths, 1_000)),
    }
}

/// With up to three decimals.
fn decimals(count: u64, one: u64) -> String {
    let (whole, rest) = (count / one, count % one * 1_000 / one);
    let text = format!("{}.{rest:03}", number(whole));
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// 1234567 is 1,234,567.
fn number(count: u64) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

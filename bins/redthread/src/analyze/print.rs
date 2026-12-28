//! What a run shows, as plain text.

use std::collections::HashMap;
use std::path::Path;

use jiff::tz::TimeZone;
use redthread_analysis::FileRead;
use redthread_core::{
    Amount, Breaks, Cause, Course, ElementId, Incident, Limit, LimitCheck, Measure, Millis,
    NoteKind, Outcome, Percentile, Phase, PhaseKind, PhaseSource, Ramp, Ratio, SampleOf, Sign,
    Signal, SlaVerdict, TimeWindow, Timeout, Timestamp,
};
use redthread_ingest::jtl::Column;
use redthread_script::{ProblemKind, Reason, Script};

use super::{Against, Findings, name_of};

/// Labels that are listed by name.
const LISTED: usize = 10;

pub(super) fn text(findings: &Findings, against: Option<&Against>, zone: &TimeZone) -> String {
    let names = names(findings.script);
    let mut lines = vec![format!("Run {}", findings.files.name)];
    lines.extend(read(findings, zone));
    for (title, section) in [
        ("Phases", phases(findings, zone)),
        (
            "Incidents",
            incidents(findings, &findings.detected.incidents, &names, zone),
        ),
        ("Slower, but no incident", notes(findings, &names, zone)),
        (
            "Against the baseline",
            against.map_or(Vec::new(), |against| compared(findings, against, &names)),
        ),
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
    let mut lines = vec![format!("  Script: {}", name_of(findings.script_file))];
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

fn incidents(
    findings: &Findings,
    incidents: &[Incident],
    names: &HashMap<ElementId, String>,
    zone: &TimeZone,
) -> Vec<String> {
    if incidents.is_empty() {
        return vec!["  None.".to_owned()];
    }
    let mut lines = Vec::new();
    for (at, one) in incidents.iter().enumerate() {
        lines.push(format!("  {}. {}", at + 1, headline(findings, one, zone)));
        lines.push(format!("    During: {}", during(findings, &one.phases)));
        lines.extend(
            one.ramp
                .map(|ramp| format!("    {}", during_the_ramp(ramp))),
        );
        lines.extend(signs(&one.signs, &one.timeouts, names, "at best"));
        if !one.consequences.is_empty() {
            lines.push("    Failed because of it:".to_owned());
        }
        let in_order = findings.script.elements.iter();
        lines.extend(in_order.filter_map(|element| {
            let failures = one.consequences.get(&element.id)?;
            let name = &names[&element.id];
            Some(format!("      {name}: {}", number(*failures)))
        }));
    }
    lines
}

/// One line for each element, and one for its timeout. `normal` says what the normal number is.
fn signs(
    signs: &[Sign],
    timeouts: &[Timeout],
    names: &HashMap<ElementId, String>,
    normal: &str,
) -> Vec<String> {
    let of_one = signs.chunk_by(|one, next| one.of == next.of);
    let lines = of_one.flat_map(|signs| {
        let of = &signs[0].of;
        let name = match of {
            SampleOf::Element(element) => &names[element],
            SampleOf::Label(label) => label,
        };
        let signs: Vec<String> = signs.iter().map(|one| sign(one, normal)).collect();
        let timeout = timeouts.iter().find(|one| one.of == *of);
        let timeout = timeout.map(|one| {
            // They differ by up to 1%, so more digits say nothing.
            let tenths = (one.after.0 + 50) / 100;
            format!("      Cut off after {} s", decimals(tenths, 10))
        });
        [format!("    {name}: {}", signs.join("; "))]
            .into_iter()
            .chain(timeout)
    });
    lines.collect()
}

fn during_the_ramp(ramp: Ramp) -> String {
    match ramp {
        Ramp::WarmUp => "It ends while users are still added.".to_owned(),
        Ramp::Break { users, recovers } => {
            let users = match users {
                0 => String::new(),
                1 => " with 1 user".to_owned(),
                users => format!(" with {} users", number(users)),
            };
            let end = match recovers {
                true => "is over while all of them are there",
                false => "lasts as long as all of them are there",
            };
            format!("It begins{users} while more are added, and {end}.")
        }
    }
}

fn notes(findings: &Findings, names: &HashMap<ElementId, String>, zone: &TimeZone) -> Vec<String> {
    let mut lines = Vec::new();
    for one in &findings.detected.notes {
        let time = |time| at(time, zone).strftime("%H:%M:%S");
        let (start, end) = (time(one.window.start()), time(one.window.end()));
        let users = match one.users {
            0 => String::new(),
            1 => ", from 1 user on".to_owned(),
            users => format!(", from {} users on", number(users)),
        };
        let what = match one.kind {
            NoteKind::WarmUp => "Warm-up, better while users are still added".to_owned(),
            NoteKind::RisesWithUsers => format!("Rises with users{users}"),
            NoteKind::SlowerStep => format!("Slower than the step before{users}"),
        };
        lines.push(format!("  {start} to {end}  {what}"));
        let normal = match one.kind {
            NoteKind::SlowerStep => "in the step before",
            NoteKind::WarmUp | NoteKind::RisesWithUsers => "at best",
        };
        lines.extend(signs(&one.signs, &[], names, normal));
    }
    lines
}

fn compared(
    findings: &Findings,
    against: &Against,
    names: &HashMap<ElementId, String>,
) -> Vec<String> {
    let mut lines = vec![format!("  Compared with the run {}.", against.name)];
    if !against.same_scripts {
        lines.push("  The scripts differ, so a change can come from the test itself.".to_owned());
    }
    let comparison = &against.comparison;
    if !comparison.is_same_load() {
        lines.push(format!(
            "  Only for information, because the load differs: up to {} users, {} in the baseline.",
            number(comparison.users),
            number(comparison.baseline_users)
        ));
    }
    if comparison.compared == 0 {
        lines.push(
            "  Nothing could be compared. It needs the same names in both scripts, and 200 samples in the same phase of both runs."
                .to_owned(),
        );
        return lines;
    }
    lines.push(format!(
        "  {} of {} requests and user actions have enough samples in both runs.",
        comparison.compared, comparison.elements
    ));
    let left_out = 0..findings.phases.phases.len();
    let left_out = left_out.filter(|at| !comparison.phases.contains(at));
    let left_out: Vec<usize> = left_out.collect();
    if !left_out.is_empty() {
        let phases = during(findings, &left_out);
        lines.push(format!(
            "  Not compared, because it has too few samples or no counterpart: {phases}"
        ));
    }
    lines.extend(worse(findings, &comparison.incidents, names));
    lines
}

/// The phases that are worse. Their numbers are those of the whole phase.
fn worse(
    findings: &Findings,
    incidents: &[Incident],
    names: &HashMap<ElementId, String>,
) -> Vec<String> {
    if incidents.is_empty() {
        return vec!["  Nothing is worse.".to_owned()];
    }
    let mut lines = Vec::new();
    for (at, one) in incidents.iter().enumerate() {
        let what = match one.signal {
            Signal::Errors => "More errors",
            Signal::Sla | Signal::Latency | Signal::Throughput => "Slower",
        };
        let phases = during(findings, &one.phases);
        lines.push(format!("  {}. {what} during: {phases}", at + 1));
        lines.extend(signs(&one.signs, &[], names, "in the baseline"));
    }
    lines
}

fn during(findings: &Findings, phases: &[usize]) -> String {
    let phases = phases.iter().map(|at| {
        let phase = &findings.phases.phases[*at];
        format!("{} with {}", kind(phase.kind), users(phase))
    });
    let phases: Vec<String> = phases.collect();
    phases.join(", ")
}

fn headline(findings: &Findings, incident: &Incident, zone: &TimeZone) -> String {
    let signal = match incident.signal {
        Signal::Errors => "Errors",
        Signal::Sla => "Over a limit",
        Signal::Latency => "Slower",
        Signal::Throughput => "Fewer requests",
    };
    let last = incident.phases.last();
    let last = last.map_or("run", |at| kind(findings.phases.phases[*at].kind));
    let course = match incident.course {
        Course::Spike => "a spike".to_owned(),
        Course::Burst => "a burst".to_owned(),
        Course::Shift => format!("until the end of the {last}"),
    };
    let breaks = match incident.breaks {
        Breaks::Run => ", breaks a limit of the run",
        Breaks::Window => ", breaks a limit for a while",
        Breaks::Nothing => "",
    };
    let time = |time| at(time, zone).strftime("%H:%M:%S");
    let (start, end) = (time(incident.window.start()), time(incident.window.end()));
    format!("{signal}, {start} to {end}, {course}{breaks}")
}

fn sign(sign: &Sign, normal: &str) -> String {
    let worst = amount(sign.worst);
    let normal = format!("{} {normal}", amount(sign.normal));
    match sign.measure {
        Measure::Errors => format!("errors {worst}, {normal}"),
        Measure::Limit(limit) => {
            let (metric, limit) = metric(limit);
            let part = match sign.whole_level {
                true => "over a whole level",
                false => "in a minute",
            };
            format!("{metric} {worst} {part}, limit {limit}")
        }
        Measure::Percentile(percentile) => {
            let name = percentile_name(percentile);
            format!("{name} {worst}, {normal}")
        }
        Measure::Throughput => {
            format!("requests per user {worst}, {normal}")
        }
    }
}

fn percentile_name(percentile: Percentile) -> String {
    match percentile.percent() {
        50 => "median".to_owned(),
        percent => format!("p{percent}"),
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
            "    {metric}, limit {limit}: {}{}",
            result(&verdict.run),
            without_consequences(findings, verdict.element, &verdict.run, None)
        ));
        for (phase, check) in findings.phases.phases.iter().zip(&verdict.phases) {
            let result = check.as_ref().map_or("no samples".to_owned(), |check| {
                let part = Some(phase.window);
                result(check) + &without_consequences(findings, verdict.element, check, part)
            });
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
        Limit::Percentile(percentile, limit) => (percentile_name(percentile), time(limit)),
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

/// The error rate that is left, when some failures go back to another one.
fn without_consequences(
    findings: &Findings,
    element: ElementId,
    check: &LimitCheck,
    part: Option<TimeWindow>,
) -> String {
    let Amount::Share { ratio } = check.measured else {
        return String::new();
    };
    let is_in = |at: Timestamp| part.is_none_or(|part| part.start() <= at && at < part.end());
    let attributed = findings.cascades.attributed.iter();
    let is_from_outside = |cause: Cause| match cause {
        Cause::Request(request) => !findings.script.is_inside(request, element),
        Cause::Outage(_) => true,
    };
    let attributed = attributed
        .filter(|one| one.element == element && is_in(one.at) && is_from_outside(one.cause));
    let failures: u64 = attributed.map(|one| one.failures).sum();
    if failures == 0 || check.outcome == Outcome::TooFew {
        return String::new();
    }
    // Rounded up, because the rate is rounded down.
    let share = (failures * 1_000_000).div_ceil(check.samples.max(1));
    let left = u64::from(ratio.millionths()).saturating_sub(share);
    let ratio = Ratio::new(u32::try_from(left).unwrap_or(0)).unwrap_or_default();
    let left = amount(Amount::Share { ratio });
    format!(", {left} without consequences")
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

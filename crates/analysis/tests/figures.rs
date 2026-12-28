//! Figures against plain sorting of the same rows.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::io::Cursor;
use std::time::Duration;

use proptest::prelude::*;
use redthread_analysis::{DefaultMethod, Method, Resources, Run, RunWriter};
use redthread_core::{
    AnalysisResult, Cascades, Figures, GroupedBy, Millis, Percentile, SampleKind, SampleOf,
    TimeWindow, Timestamp,
};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::{Scenario, generate};

/// A user action and its request have the same name.
const JMX: &str = r#"<jmeterTestPlan><hashTree>
  <TestPlan testname="Plan" enabled="true"/><hashTree>
    <ThreadGroup testname="Group" enabled="true"/><hashTree>
      <TransactionController testname="Search" enabled="true"/><hashTree>
        <HTTPSamplerProxy testname="Search" enabled="true"/><hashTree/>
        <HTTPSamplerProxy testname="Open ${id}" enabled="true"/><hashTree/>
      </hashTree>
    </hashTree>
  </hashTree>
</hashTree></jmeterTestPlan>"#;

/// The labels of the results, with what is measured under them. `Other` isn't in the script.
const LABELS: [(&str, SampleKind, &str); 6] = [
    ("Search", SampleKind::UserAction, "Search"),
    ("Search", SampleKind::Request, "Search"),
    ("Open 1", SampleKind::Request, "Open ${id}"),
    ("Open 2", SampleKind::Request, "Open ${id}"),
    ("Other", SampleKind::UserAction, "label: Other"),
    ("Other", SampleKind::Request, "label: Other"),
];

/// A whole bucket.
const START: i64 = 1_772_528_400_000;
const BUCKET: i64 = 10_000;

#[derive(Debug, Clone)]
struct Sample {
    label: usize,
    after: i64,
    elapsed: u64,
    /// The pauses of a user action, which its time leaves out.
    pauses: u64,
    success: bool,
    in_second_file: bool,
}

fn sample() -> impl Strategy<Value = Sample> {
    // Few different times, so that many are equal.
    let elapsed = prop_oneof![0..20_u64, 0..30_000_u64];
    (
        0..LABELS.len(),
        0..6 * BUCKET,
        elapsed,
        0..10_000_u64,
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(label, after, elapsed, pauses, success, in_second_file)| Sample {
                label,
                after,
                elapsed,
                pauses: match LABELS[label].1 {
                    SampleKind::UserAction => pauses,
                    _ => 0,
                },
                success,
                in_second_file,
            },
        )
}

fn jtl<'a>(samples: impl Iterator<Item = &'a Sample>) -> String {
    let mut text =
        String::from("timeStamp,elapsed,label,responseMessage,threadName,success,IdleTime\n");
    for (number, one) in samples.enumerate() {
        let (label, kind, _) = LABELS[one.label];
        let message = match kind {
            SampleKind::UserAction => {
                "\"Number of samples in transaction : 1, number of failing samples : 0\""
            }
            _ => "OK",
        };
        writeln!(
            text,
            "{},{},{label},{message},Group 1-{number},{},{}",
            START + one.after,
            one.elapsed,
            one.success,
            one.pauses
        )
        .expect("a text takes any text");
    }
    text
}

fn script() -> Script {
    let jmx = jmx::read(Cursor::new(JMX), &Limits::JMX).expect("the script should be read");
    Script::new(&jmx, &[]).expect("the script should be followed")
}

type Named = BTreeMap<(String, SampleKind), Figures>;

/// The figures of a part or of the whole run, by the name of what they are about.
async fn figures(
    results: &[String],
    part: Option<TimeWindow>,
    percentiles: &[Percentile],
) -> Named {
    let script = script();
    let folder = tempfile::tempdir().expect("a folder");
    let path = |name: &str| folder.path().join(name);
    let create = |name: &str| File::create(path(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer =
        RunWriter::new(&script, &dependencies, create("rows"), create("needs")).expect("a writer");
    for one in results {
        writer
            .add(Cursor::new(one), &Settings::default())
            .expect("the results should be read");
    }
    writer.finish().expect("the files should be written");
    let run = Run::new(
        &script,
        &path("rows"),
        &path("counts"),
        &Resources::default(),
    )
    .await
    .expect("the run should be opened");
    let figures = DefaultMethod
        .figures(&run, part.or(run.span()).expect("a run"), &[], percentiles)
        .await
        .expect("the figures should be worked out");
    let number = figures.len();
    let named = figures.into_iter().map(|one| {
        let name = match &one.of {
            SampleOf::Label(label) => format!("label: {label}"),
            SampleOf::Element(id) => {
                let mut elements = script.elements.iter();
                let element = elements.find(|element| element.id == *id);
                element.expect("an element of the script").name.clone()
            }
        };
        ((name, one.kind), one)
    });
    let named: Named = named.collect();
    assert_eq!(named.len(), number, "one of each");
    named
}

fn check(samples: &[Sample], part: TimeWindow, percents: &[u8], figures: &Named) {
    let of_part = |one: &&Sample| {
        let start = START + one.after;
        part.start().as_millis() <= start && start < part.end().as_millis()
    };
    let mut expected: BTreeMap<(String, SampleKind), Vec<&Sample>> = BTreeMap::new();
    for one in samples.iter().filter(of_part) {
        let (_, kind, name) = LABELS[one.label];
        expected
            .entry((name.to_owned(), kind))
            .or_default()
            .push(one);
    }
    let starts = samples.iter().map(|one| START + one.after);
    let ends = samples
        .iter()
        .map(|one| START + one.after + (one.elapsed + one.pauses).cast_signed());
    let start = starts.min().unwrap_or(0).max(part.start().as_millis());
    let end = ends.max().unwrap_or(0).min(part.end().as_millis());

    assert_eq!(
        figures.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (figures, samples) in figures.values().zip(expected.values()) {
        let mut times: Vec<u64> = samples.iter().map(|one| one.elapsed).collect();
        times.sort_unstable();
        let count = times.len() as u64;
        let total: u64 = times.iter().sum();
        let failures = samples.iter().filter(|one| !one.success).count() as u64;
        assert_eq!(figures.samples, count);
        assert_eq!(figures.failures, failures);
        assert_eq!(
            u64::from(figures.error_rate().millionths()),
            failures * 1_000_000 / count
        );
        assert_eq!(
            figures.average(),
            Duration::from_nanos(total * 1_000_000 / count)
        );
        assert_eq!(figures.length, Millis((end - start).unsigned_abs()));
        for &percent in percents {
            // The first one that has at least this share of all at or below it.
            let reached = times.iter().find(|&&time| {
                let at_most = times.iter().filter(|&&other| other <= time).count() as u64;
                at_most * 100 >= count * u64::from(percent)
            });
            let percentile = Percentile::new(percent).expect("a percentile");
            assert_eq!(
                Some(&figures.percentiles[&percentile].0),
                reached,
                "p{percent}"
            );
        }
        assert_eq!(figures.percentiles.len(), percents.len());
    }
}

fn part(from: i64, buckets: i64) -> TimeWindow {
    let at = |bucket| Timestamp::from_millis(START + bucket * BUCKET);
    TimeWindow::new(at(from), at(from + buckets)).expect("from start to end")
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn figures_equal_plain_sorting(
        samples in prop::collection::vec(sample(), 1..200),
        (from, buckets) in (0..6_i64, 1..7_i64),
    ) {
        let percents = [1, 50, 90, 95, 100];
        let percentiles = percents.map(|one| Percentile::new(one).expect("a percentile"));
        let (first, second): (Vec<&Sample>, Vec<&Sample>) =
            samples.iter().partition(|one| !one.in_second_file);
        let one_file = [jtl(samples.iter())];
        let two_files = [jtl(first.into_iter()), jtl(second.into_iter())];
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        for part in [None, Some(part(from, buckets))] {
            let one = runtime.block_on(figures(&one_file, part, &percentiles));
            check(&samples, part.unwrap_or(self::part(0, 10)), &percents, &one);
            let two = runtime.block_on(figures(&two_files, part, &percentiles));
            prop_assert_eq!(&one, &two, "two files give what one gives");
        }
    }
}

/// Without the message, no row says whether it is a request. The script does, for its own.
#[tokio::test]
async fn the_script_says_what_the_results_do_not() {
    let results = format!(
        "timeStamp,elapsed,label,threadName,success\n\
        {START},10,Open 1,Group 1-1,true\n\
        {START},10,Other,Group 1-2,true\n"
    );
    let figures = figures(&[results], None, &[]).await;
    let kinds: Vec<(&str, SampleKind)> = figures
        .keys()
        .map(|(name, kind)| (name.as_str(), *kind))
        .collect();
    let expected = [
        ("Open ${id}", SampleKind::Request),
        ("label: Other", SampleKind::Unknown),
    ];
    assert_eq!(kinds, expected);
}

#[test]
fn throughput_is_per_second_of_the_part_that_ran() {
    let figures = Figures {
        of: SampleOf::Label(String::new()),
        kind: SampleKind::Request,
        samples: 30,
        failures: 0,
        consequences: 0,
        total: Millis(0),
        length: Millis(4_000),
        percentiles: BTreeMap::new(),
    };
    assert_eq!(figures.throughput(), 7_500);
}

/// Without limits.
async fn result(jmx: &[u8], results: &[u8], left_out: &[TimeWindow]) -> AnalysisResult {
    let jmx = jmx::read(Cursor::new(jmx), &Limits::JMX).expect("the script should be read");
    let script = Script::new(&jmx, &[]).expect("the script should be followed");
    let folder = tempfile::tempdir().expect("a folder");
    let path = |name: &str| folder.path().join(name);
    let create = |name: &str| File::create(path(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer =
        RunWriter::new(&script, &dependencies, create("rows"), create("needs")).expect("a writer");
    writer
        .add(Cursor::new(results), &Settings::default())
        .expect("the results should be read");
    writer.finish().expect("the files should be written");
    let run = Run::new(&script, &path("rows"), folder.path(), &Resources::default())
        .await
        .expect("the run should be opened");
    let nothing = Cascades {
        outages: Vec::new(),
        attributed: Vec::new(),
        skipped: Vec::new(),
    };
    run.result(&script, GroupedBy::Script, &nothing, None, None, left_out)
        .await
        .expect("the result")
}

/// Of the rows of one thread group, or of all: the most users, and the samples, the failures and
/// the 99th percentile of its user actions, or of its requests without any.
fn plain(results: &[u8], group: &str, users: &str) -> (u64, u64, u64, u64) {
    let mut most = 0;
    let (mut actions, mut requests) = (Vec::new(), Vec::new());
    for line in csv::Reader::from_reader(results).deserialize() {
        let line: BTreeMap<String, String> = line.expect("testgen writes sound CSV");
        if !line["threadName"].starts_with(group) {
            continue;
        }
        let number = |column: &str| line[column].parse::<u64>().expect("a number");
        most = number(users).max(most);
        // A user action that was cut off has no message. Every request has one.
        let message = &line["responseMessage"];
        let is_action =
            message.is_empty() || message.starts_with("Number of samples in transaction");
        let rows = if is_action {
            &mut actions
        } else {
            &mut requests
        };
        rows.push((number("elapsed"), line["success"] != "true"));
    }
    let mut rows = if actions.is_empty() {
        requests
    } else {
        actions
    };
    rows.sort_unstable();
    let failures = rows.iter().filter(|(_, failed)| *failed).count() as u64;
    let p99 = rows[(rows.len() * 99).div_ceil(100) - 1].0;
    (most, rows.len() as u64, failures, p99)
}

#[tokio::test]
async fn the_chart_of_each_scenario_agrees_with_its_table() {
    for scenario in [
        Scenario::CleanRun,
        Scenario::LoginCascade,
        Scenario::ErrorBurst,
        Scenario::GeneralOutage,
        Scenario::Regression,
        Scenario::LoadOnly,
        Scenario::PoolSaturation,
    ] {
        let data = generate(scenario, 1).expect("a scenario");
        let found = result(&data.script, &data.results, &[]).await;
        let groups = if matches!(scenario, Scenario::LoadOnly) {
            3
        } else {
            2
        };
        assert_eq!(found.scenarios.len(), 1 + groups, "{scenario:?}");
        for one in &found.scenarios {
            let context = format!("{scenario:?}, {:?}", one.name);
            let all = one.all.expect("samples");
            let sum = |of: fn(&redthread_core::ScenarioPoint) -> u64| {
                one.points.iter().map(of).sum::<u64>()
            };
            assert_eq!(sum(|point| point.samples), all.samples, "{context}");
            assert_eq!(sum(|point| point.failures), all.failures, "{context}");
            let total = sum(|point| point.average.map_or(0, |average| average.0 * point.samples));
            // Both averages are rounded to whole milliseconds.
            let off = total.abs_diff(all.average.0 * all.samples);
            assert!(off <= all.samples, "{context}: {off}");

            let (group, column) = match &one.name {
                Some(name) => (name.as_str(), "grpThreads"),
                None => ("", "allThreads"),
            };
            let users = one.points.iter().filter_map(|point| point.users).max();
            let measured = (users.expect("users"), all.samples, all.failures, all.p99.0);
            assert_eq!(measured, plain(&data.results, group, column), "{context}");
        }

        let whole = &found.scenarios[0];
        assert_eq!(whole.rows.len(), found.figures.len());
        for row in &whole.rows {
            let figures = found.figures.iter().find(|one| one.of == row.of);
            let figures = figures.expect("the figures of the same element");
            let totals = row.totals;
            assert_eq!(totals.samples, figures.samples);
            assert_eq!(totals.failures, figures.failures);
            assert_eq!(totals.p90, figures.percentiles[&Percentile::P90]);
            assert_eq!(totals.p95, figures.percentiles[&Percentile::P95]);
        }
        // Each element is in the table of its own thread group, and in no other.
        let groups = &found.scenarios[1..];
        let of_groups: Vec<_> = groups.iter().flat_map(|one| &one.rows).collect();
        assert!(of_groups.into_iter().eq(&whole.rows), "{scenario:?}");
        let actions: u64 = groups.iter().map(|one| one.actions).sum();
        assert_eq!(whole.actions, actions);
        let shares = groups.iter().map(|one| one.share.expect("a plan"));
        let shares: u32 = shares.map(|share| share.millionths()).sum();
        assert!(shares.abs_diff(1_000_000) < 3, "{scenario:?}: {shares}");
    }
}

#[tokio::test]
async fn time_that_is_left_out_stays_in_the_chart_and_not_in_the_table() {
    let data = generate(Scenario::ErrorBurst, 1).expect("a scenario");
    let whole = result(&data.script, &data.results, &[]).await;
    let last = whole.phases.last().expect("phases").phase.window.end();
    let minutes = |count: i64| Timestamp::from_millis(last.as_millis() - count * 60_000);
    let window = TimeWindow::new(minutes(10), minutes(5)).expect("a window");
    let found = result(&data.script, &data.results, &[window]).await;
    assert_eq!(found.left_out.len(), 1);

    let (before, after) = (&whole.scenarios[0], &found.scenarios[0]);
    assert_eq!(before.points, after.points);
    let kept = after.points.iter().filter(|point| {
        let mut windows = found.left_out.iter();
        !windows.any(|window| window.start() <= point.at && point.at < window.end())
    });
    let kept: u64 = kept.map(|point| point.samples).sum();
    let samples = after.all.expect("samples").samples;
    assert_eq!(samples, kept);
    assert!(samples < before.all.expect("samples").samples);
    for row in &after.rows {
        let figures = found.figures.iter().find(|one| one.of == row.of);
        let figures = figures.expect("the figures of the same element");
        assert_eq!(row.totals.samples, figures.samples);
        assert_eq!(row.totals.p95, figures.percentiles[&Percentile::P95]);
    }
}

//! Figures against plain sorting of the same rows.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::io::Cursor;
use std::time::Duration;

use proptest::prelude::*;
use redthread_analysis::{DefaultMethod, Method, Resources, Run, RunWriter};
use redthread_core::{Figures, Millis, Percentile, SampleKind, SampleOf, TimeWindow, Timestamp};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};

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

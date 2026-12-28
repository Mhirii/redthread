//! Whether limits hold, against the expected files and results made by hand.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Cursor;

use redthread_analysis::{DefaultMethod, Resources, Run, RunWriter, read_slas};
use redthread_core::{
    Amount, ElementId, Limit, Millis, Outcome, Percentile, PhaseKind, Phases, Ratio, SlaVerdicts,
};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::expected::{self, Expected, Metric};
use redthread_testgen::{Scenario, generate};

const SCENARIOS: [Scenario; 7] = [
    Scenario::CleanRun,
    Scenario::LoginCascade,
    Scenario::ErrorBurst,
    Scenario::GeneralOutage,
    Scenario::Regression,
    Scenario::LoadOnly,
    Scenario::PoolSaturation,
];

struct Found {
    phases: Phases,
    slas: SlaVerdicts,
    /// Names from the thread group down.
    paths: HashMap<ElementId, String>,
}

async fn found(script: &[u8], results: &[u8], slas: &str) -> Found {
    let jmx = jmx::read(Cursor::new(script), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let folder = tempfile::tempdir().expect("a folder");
    let create = |name: &str| File::create(folder.path().join(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer = RunWriter::new(&script, &dependencies, create("rows"), create("needs"))
        .expect("the files are begun");
    let file = writer.add(Cursor::new(results), &Settings::default());
    file.expect("the results are read");
    writer.finish().expect("the files are written");
    let (rows, resources) = (folder.path().join("rows"), Resources::default());
    let run = Run::new(&script, &rows, folder.path(), &resources).await;
    let run = run.expect("the run is opened");
    let phases = run.phases(&script).await.expect("the phases");
    let slas = read_slas(slas).expect("the limits are read");
    let slas = run.verdicts(&script, &slas, &DefaultMethod, &phases.phases, &[]);
    let slas = slas.await.expect("the verdicts");
    let mut paths: HashMap<ElementId, String> = HashMap::new();
    for one in &script.elements {
        let around = one.parent.map(|parent| format!("{} > ", paths[&parent]));
        paths.insert(one.id, around.unwrap_or_default() + &one.name);
    }
    Found {
        phases,
        slas,
        paths,
    }
}

fn same_kind(kind: PhaseKind) -> expected::PhaseKind {
    match kind {
        PhaseKind::RampUp => expected::PhaseKind::RampUp,
        PhaseKind::Steady => expected::PhaseKind::Steady,
        PhaseKind::Step => expected::PhaseKind::Step,
        PhaseKind::Climb => expected::PhaseKind::Climb,
        PhaseKind::RampDown => panic!("no scenario has one"),
    }
}

#[tokio::test]
async fn broken_limits_are_those_of_the_expected_files() {
    for scenario in SCENARIOS {
        for seed in [1, 7] {
            let data = generate(scenario, seed).expect("a scenario");
            let found = found(&data.script, &data.results, data.slas).await;
            assert!(found.slas.without_samples.is_empty());
            assert!(found.slas.unknown.is_empty());
            let mut broken = BTreeMap::new();
            for one in &found.slas.verdicts {
                let metric = match one.limit {
                    Limit::Average(_) => Metric::AvgMs,
                    Limit::Percentile(..) => Metric::P90Ms,
                    Limit::ErrorRate(_) => Metric::ErrorRate,
                };
                let phases = found.phases.phases.iter().zip(&one.phases);
                let phases = phases.filter(|(_, check)| {
                    check.is_some_and(|check| check.outcome == Outcome::Broken)
                });
                let phases: Vec<_> = phases.map(|(phase, _)| same_kind(phase.kind)).collect();
                if one.run.outcome == Outcome::Broken {
                    broken.insert((found.paths[&one.element].clone(), metric), phases);
                } else {
                    assert!(phases.is_empty(), "{one:?}");
                }
            }
            let expected: Expected = serde_json::from_str(data.expected).expect("the file");
            let expected = expected.broken_limits.into_iter();
            let expected: BTreeMap<_, _> = expected
                .map(|one| ((one.element, one.metric), one.phases))
                .collect();
            assert_eq!(broken, expected, "{scenario:?} {seed}");
        }
    }
}

/// `Visit` holds `Search` and the user action `Order`, which holds `Pay`. `Ping` is outside.
const SHOP: &str = r#"<jmeterTestPlan><hashTree>
  <TestPlan testname="Plan" enabled="true"/><hashTree>
    <ThreadGroup testname="Users" enabled="true"/><hashTree>
      <TransactionController testname="Visit" enabled="true"/><hashTree>
        <HTTPSamplerProxy testname="Search" enabled="true"/><hashTree/>
        <TransactionController testname="Order" enabled="true"/><hashTree>
          <HTTPSamplerProxy testname="Pay" enabled="true"/><hashTree/>
        </hashTree>
      </hashTree>
      <HTTPSamplerProxy testname="Ping" enabled="true"/><hashTree/>
      <HTTPSamplerProxy testname="Never" enabled="true"/><hashTree/>
      <HTTPSamplerProxy testname="Off" enabled="false"/><hashTree/>
    </hashTree>
  </hashTree>
</hashTree></jmeterTestPlan>"#;

/// So many iterations of one thread, one per second, with the milliseconds and success of `Ping`.
async fn shop(slas: &str, pings: &[(i64, bool)]) -> Found {
    let mut results = "timeStamp,elapsed,label,responseMessage,threadName,success\n".to_owned();
    for (second, (elapsed, success)) in pings.iter().enumerate() {
        let start = 1_772_528_400_000 + second as i64 * 1_000;
        let action = "\"Number of samples in transaction : 1, number of failing samples : 0\"";
        for (after, elapsed, label, message, success) in [
            (0, 100, "Search", "OK", true),
            (100, 200, "Pay", "OK", true),
            (100, 200, "Order", action, true),
            (0, 300, "Visit", action, true),
            (300, *elapsed, "Ping", "OK", *success),
        ] {
            let start = start + after;
            results += &format!("{start},{elapsed},{label},{message},Users 1-1,{success}\n");
        }
    }
    found(SHOP.as_bytes(), results.as_bytes(), slas).await
}

impl Found {
    /// The name, the limit and the outcome of each.
    fn outcomes(&self) -> Vec<(&str, Limit, Outcome)> {
        let verdicts = self.slas.verdicts.iter();
        let name = |element| self.paths[element].rsplit(" > ").next().expect("a name");
        verdicts
            .map(|one| (name(&one.element), one.limit, one.run.outcome))
            .collect()
    }
}

#[tokio::test]
async fn the_default_is_for_the_outermost_and_an_override_for_any() {
    use Outcome::{Broken, Kept};
    let p90 =
        |millis| Limit::Percentile(Percentile::new(90).expect("a percentile"), Millis(millis));
    let average = |millis| Limit::Average(Millis(millis));
    let slas = "
default: { avg_ms: 299, p90_ms: 300 }
overrides:
  Ping: { avg_ms: 400 }
  Pay: { p90_ms: 199 }
  Order: {}
  Off: { avg_ms: 1 }
  Gone: { avg_ms: 1 }
";
    let found = shop(slas, &[(300, true); 30]).await;
    let expected = [
        ("Visit", average(299), Broken),
        ("Visit", p90(300), Kept),
        ("Pay", p90(199), Broken),
        ("Ping", average(400), Kept),
        ("Ping", p90(300), Kept),
    ];
    assert_eq!(found.outcomes(), expected);
    let without: Vec<&str> = (found.slas.without_samples.iter())
        .map(|one| found.paths[one].as_str())
        .collect();
    assert_eq!(without, ["Users > Never"]);
    assert_eq!(found.slas.unknown, ["Gone", "Off"]);
}

#[tokio::test]
async fn a_limit_is_broken_from_the_first_bit_over_it() {
    let slas = "overrides: { Ping: { avg_ms: 100, error_rate: 0.05 } }";
    let outcomes = async |pings: &[(i64, bool)]| -> Vec<Outcome> {
        let found = shop(slas, pings).await;
        found.outcomes().iter().map(|one| one.2).collect()
    };
    let mut pings = [(100, true); 20];
    // 5% of 20.
    pings[0].1 = false;
    assert_eq!(outcomes(&pings).await, [Outcome::Kept, Outcome::Kept]);
    // The average is 100.05 ms, which is shown as 100 ms.
    pings[1] = (101, false);
    assert_eq!(outcomes(&pings).await, [Outcome::Broken, Outcome::Broken]);
    let found = shop(slas, &pings).await;
    let [average, errors] = &found.slas.verdicts[..] else {
        panic!("two verdicts");
    };
    let millis = Millis(100);
    assert_eq!(average.run.measured, Amount::Time { millis });
    let ratio = Ratio::new(100_000).expect("10%");
    assert_eq!(errors.run.measured, Amount::Share { ratio });
    assert_eq!(errors.run.samples, 20);
    let few = outcomes(&pings[..19]).await;
    assert_eq!(few, [Outcome::TooFew, Outcome::TooFew]);
}

#[test]
fn a_file_that_makes_no_sense_says_why() {
    for (text, message) in [
        ("default: { max_ms: 5 }", "`max_ms` isn't a limit"),
        ("default: { p0_ms: 5 }", "`p0_ms` isn't a limit"),
        ("default: { p101_ms: 5 }", "`p101_ms` isn't a limit"),
        (
            "default: { avg_ms: 1.5 }",
            "`avg_ms` needs whole milliseconds",
        ),
        (
            "default: { p90_ms: -1 }",
            "`p90_ms` needs whole milliseconds",
        ),
        ("default: { error_rate: 5 }", "`error_rate` is a share"),
        (
            "default: { avg_ms: 500ms }",
            "`avg_ms` needs whole milliseconds",
        ),
        ("default: { error_rate: 1% }", "`error_rate` is a share"),
        ("default: { avg_ms: [5] }", "line 1"),
        ("defaults: { avg_ms: 5 }", "defaults"),
        ("default: {}", "there is no limit in it"),
        ("overrides: { Ping: {} }", "there is no limit in it"),
        ("", "there is no limit in it"),
    ] {
        let error = read_slas(text).expect_err(text).to_string();
        assert!(error.contains(message), "{text}: {error}");
    }
}

#[test]
fn a_wrong_value_comes_with_its_line() {
    for (text, line) in [
        ("default:\n  avg_ms: 5\n  max_ms: 9\n", "line 3: `max_ms`"),
        ("default:\n  p90_ms: soon\n", "line 2: `p90_ms`"),
        (
            "overrides:\n  Pay:\n    error_rate: 5\n",
            "line 3: `error_rate`",
        ),
    ] {
        let error = read_slas(text).expect_err(text).to_string();
        assert!(error.starts_with(line), "{text}: {error}");
    }
}

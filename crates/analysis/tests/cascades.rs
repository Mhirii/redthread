//! What goes back to what, against the expected files, the truth of `testgen` and made by hand.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::Cursor;

use redthread_analysis::{DefaultMethod, Method, Resources, Run, RunWriter};
use redthread_core::{Cascades, Cause, ElementId, SampleOf, TimeWindow, Timestamp};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::expected::{Expected, Incident};
use redthread_testgen::{Scenario, Twist, generate, twisted};

const SEEDS: [u64; 3] = [1, 7, 4242];

struct Found {
    cascades: Cascades,
    /// Of the whole run, by the path of the element.
    failures: BTreeMap<String, u64>,
    paths: HashMap<ElementId, String>,
}

impl Found {
    /// The causes of the failures of an element, with how many go back to each.
    fn causes(&self, path: &str) -> BTreeMap<String, u64> {
        let mut causes = BTreeMap::new();
        for one in &self.cascades.attributed {
            if self.paths[&one.element] == path {
                let cause = match one.cause {
                    Cause::Request(request) => self.paths[&request].clone(),
                    Cause::Outage(_) => "outage".to_owned(),
                };
                *causes.entry(cause).or_default() += one.failures;
            }
        }
        causes
    }
}

impl Found {
    /// In seconds after the start.
    fn outages(&self) -> Vec<(i64, i64)> {
        let seconds = |at: Timestamp| (at.as_millis() - START) / 1_000;
        let outages = self.cascades.outages.iter().map(|one| one.window);
        let outages = outages.map(|one| (seconds(one.start()), seconds(one.end())));
        outages.collect()
    }
}

/// Names from the thread group down.
fn paths(script: &Script) -> HashMap<ElementId, String> {
    let mut paths: HashMap<ElementId, String> = HashMap::new();
    for one in &script.elements {
        let around = one.parent.map(|parent| format!("{} > ", paths[&parent]));
        paths.insert(one.id, around.unwrap_or_default() + &one.name);
    }
    paths
}

async fn found(script: &[u8], results: &[&[u8]]) -> Found {
    let jmx = jmx::read(Cursor::new(script), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let folder = tempfile::tempdir().expect("a folder");
    let path = |name: &str| folder.path().join(name);
    let create = |name: &str| File::create(path(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer = RunWriter::new(&script, &dependencies, create("rows"), create("needs"))
        .expect("the files are begun");
    let mut files = Vec::new();
    for one in results {
        let file = writer.add(Cursor::new(one), &Settings::default());
        files.push(file.expect("the results are read"));
    }
    writer.finish().expect("the files are written");
    let resources = Resources::default();
    let run = Run::new(&script, &path("rows"), folder.path(), &resources).await;
    let run = run.expect("the run is opened");
    let needs = path("needs");
    let cascades = run.cascades(&script, &dependencies, &needs, &files).await;
    let whole = run.span().expect("a run with rows");
    let figures = DefaultMethod.figures(&run, whole, &[], &[]).await;
    let paths = paths(&script);
    let failures = figures.expect("the figures").into_iter();
    let failures = failures.filter_map(|one| match one.of {
        SampleOf::Element(element) => Some((paths[&element].clone(), one.failures)),
        SampleOf::Label(_) => None,
    });
    Found {
        cascades: cascades.expect("the cascades"),
        failures: failures.collect(),
        paths,
    }
}

fn incident(expected: &str) -> Incident {
    let expected: Expected = serde_json::from_str(expected).expect("the expected file");
    expected.incidents.into_iter().next().expect("an incident")
}

#[tokio::test]
async fn every_failure_of_the_cascade_is_under_the_login() {
    for seed in SEEDS {
        let data = generate(Scenario::LoginCascade, seed).expect("a scenario");
        let incident = incident(data.expected);
        let login = incident.symptom.expect("one symptom").element;
        let found = found(&data.script, &[&data.results]).await;
        assert!(found.cascades.outages.is_empty());
        assert!(found.cascades.skipped.is_empty());
        let under = incident
            .consequences
            .iter()
            .chain(&incident.failed_containers);
        for one in under {
            let failures = found.failures[&one.element];
            assert!(failures > 0);
            let causes = found.causes(&one.element);
            assert_eq!(
                causes,
                [(login.clone(), failures)].into(),
                "{}",
                one.element
            );
        }
        for one in incident.must_stay_healthy.iter().chain([&login]) {
            assert!(found.causes(one).is_empty(), "{one}");
        }
        let window = incident.cause_window;
        for one in &found.cascades.attributed {
            let at = one.cause_at.as_millis();
            let from = window.start.as_millisecond();
            assert!(from <= at && at < window.end.as_millisecond());
            assert!(!one.is_guess || found.paths[&one.element].ends_with("/confirm"));
        }
    }
}

#[tokio::test]
async fn nothing_in_an_outage_goes_back_to_a_request() {
    for seed in SEEDS {
        let data = generate(Scenario::GeneralOutage, seed).expect("a scenario");
        let incident = incident(data.expected);
        let found = found(&data.script, &[&data.results]).await;
        let at = |time: jiff::Timestamp| Timestamp::from_millis(time.as_millisecond());
        let (start, end) = (
            at(incident.cause_window.start),
            at(incident.cause_window.end),
        );
        let window = TimeWindow::new(start, end).expect("from start to end");
        let outages: Vec<TimeWindow> = found
            .cascades
            .outages
            .iter()
            .map(|one| one.window)
            .collect();
        assert_eq!(outages, [window]);

        // What fails later for a value lost in it, and the user actions of both.
        let lists = [&incident.consequences, &incident.failed_containers];
        let listed: BTreeSet<&str> = lists
            .into_iter()
            .flatten()
            .map(|one| one.element.as_str())
            .collect();
        let mut seen = BTreeSet::new();
        for one in &found.cascades.attributed {
            assert_eq!(one.cause, Cause::Outage(window));
            let path = found.paths[&one.element].as_str();
            assert!(listed.contains(path), "{path}");
            seen.insert(path);
            let is_action = incident
                .failed_containers
                .iter()
                .any(|one| one.element == path);
            assert!(is_action || one.at >= end, "{path} at {:?}", one.at);
        }
        assert_eq!(seen, listed);
    }
}

#[tokio::test]
async fn scenarios_without_a_cascade_have_none() {
    for scenario in [Scenario::CleanRun, Scenario::ErrorBurst] {
        let data = generate(scenario, 1).expect("a scenario");
        let found = found(&data.script, &[&data.results]).await;
        assert!(found.cascades.outages.is_empty());
        let product = "TG_01 - Shoppers > T02_Browse catalogue > Get product ${productId}";
        for one in &found.cascades.attributed {
            // Only the user action around it.
            assert_eq!(
                found.paths[&one.element],
                "TG_01 - Shoppers > T02_Browse catalogue"
            );
            let Cause::Request(cause) = one.cause else {
                panic!("no outage");
            };
            assert_eq!(found.paths[&cause], product);
        }
    }
}

#[tokio::test]
async fn what_never_ran_is_listed_with_its_cause() {
    let twist = Twist {
        next_loop: true,
        ..Twist::default()
    };
    let (script, results, truth) = twisted(Scenario::LoginCascade, 1, twist).expect("a scenario");
    // As two injectors with the same results.
    let found = found(&script, &[&results, &results]).await;
    assert_eq!(found.cascades.skipped.len(), 7);
    for one in &found.cascades.skipped {
        let (path, cause) = (&found.paths[&one.element], &found.paths[&one.because_of]);
        assert_eq!(one.times, 2 * truth.skipped[path], "{path}");
        assert!(cause.ends_with("POST /api/session"), "{cause}");
    }
}

/// Login gives a token that `Read` and `Write` send. `Write` gives an order that `Confirm` sends.
/// `Search`, `News` and `Feed` need nothing.
const SHOP: &str = r#"<jmeterTestPlan><hashTree>
  <TestPlan testname="Plan" enabled="true"/><hashTree>
    <ThreadGroup testname="Users" enabled="true"/><hashTree>
      <HTTPSamplerProxy testname="Login" enabled="true"/><hashTree>
        <RegexExtractor testname="token" enabled="true">
          <stringProp name="RegexExtractor.refname">token</stringProp>
          <stringProp name="RegexExtractor.default">none</stringProp>
        </RegexExtractor><hashTree/>
      </hashTree>
      <HTTPSamplerProxy testname="Search" enabled="true"/><hashTree/>
      <HTTPSamplerProxy testname="News" enabled="true"/><hashTree/>
      <TransactionController testname="Order" enabled="true"/><hashTree>
        <HTTPSamplerProxy testname="Read" enabled="true">
          <stringProp name="HTTPSampler.path">/${token}</stringProp>
        </HTTPSamplerProxy><hashTree/>
        <HTTPSamplerProxy testname="Write" enabled="true">
          <stringProp name="HTTPSampler.path">/${token}</stringProp>
        </HTTPSamplerProxy><hashTree>
          <RegexExtractor testname="order" enabled="true">
            <stringProp name="RegexExtractor.refname">order</stringProp>
            <stringProp name="RegexExtractor.default">none</stringProp>
          </RegexExtractor><hashTree/>
        </hashTree>
        <HTTPSamplerProxy testname="Confirm" enabled="true">
          <stringProp name="HTTPSampler.path">/${order}</stringProp>
        </HTTPSamplerProxy><hashTree/>
      </hashTree>
    </hashTree>
    <ThreadGroup testname="Machines" enabled="true"/><hashTree>
      <HTTPSamplerProxy testname="Feed" enabled="true"/><hashTree/>
    </hashTree>
  </hashTree>
</hashTree></jmeterTestPlan>"#;

const REQUESTS: [&str; 6] = ["Login", "Search", "News", "Read", "Write", "Confirm"];
const START: i64 = 1_772_528_400_000;

/// One iteration of a thread, with a second for each request. Those in `failed` fail.
fn iteration(results: &mut String, thread: u32, second: i64, failed: &[&str]) {
    let mut line = |after: i64, label: &str, message: &str, success: bool| {
        let start = START + (second + after) * 1_000;
        *results += &format!("{start},10,{label},{message},Users 1-{thread},{success}\n");
    };
    for (after, request) in REQUESTS.iter().enumerate() {
        line(after as i64, request, "OK", !failed.contains(request));
    }
    let failing = failed.iter().any(|one| REQUESTS[3..].contains(one));
    let message = "\"Number of samples in transaction : 3, number of failing samples : 0\"";
    line(3, "Order", message, !failing);
}

/// Thirty threads that work once, and then the iterations given for each second.
async fn shop(then: impl Fn(&mut String)) -> Found {
    shop_of(SHOP, then).await
}

async fn shop_of(script: &str, then: impl Fn(&mut String)) -> Found {
    let mut results = "timeStamp,elapsed,label,responseMessage,threadName,success\n".to_owned();
    for thread in 1..=30 {
        iteration(&mut results, thread, 0, &[]);
    }
    then(&mut results);
    found(script.as_bytes(), &[results.as_bytes()]).await
}

const ALL_THAT_NEED_IT: [&str; 4] = ["Login", "Read", "Write", "Confirm"];

#[tokio::test]
async fn a_failure_of_its_own_stays_one() {
    let found = shop(|results| {
        for thread in 1..=6 {
            iteration(results, thread, 60, &ALL_THAT_NEED_IT);
        }
        // Their login worked, in the same seconds.
        iteration(results, 7, 60, &["Read"]);
        iteration(results, 8, 60, &["Write", "Confirm"]);
        for thread in 9..=30 {
            iteration(results, thread, 60, &[]);
        }
    })
    .await;
    assert!(found.cascades.outages.is_empty(), "{:?}", found.cascades);
    let causes = |name: &str| found.causes(&format!("Users > {name}"));
    let of = |causes: &[(&str, u64)]| -> BTreeMap<String, u64> {
        let causes = causes.iter();
        causes
            .map(|(name, times)| (format!("Users > {name}"), *times))
            .collect()
    };
    assert_eq!(found.failures["Users > Order > Read"], 7);
    assert_eq!(causes("Order > Read"), of(&[("Login", 6)]));
    assert_eq!(causes("Order > Write"), of(&[("Login", 6)]));
    // Through the order that was never written.
    assert_eq!(
        causes("Order > Confirm"),
        of(&[("Login", 6), ("Order > Write", 1)])
    );
    let actions = [("Login", 6), ("Order > Read", 1), ("Order > Write", 1)];
    assert_eq!(causes("Order"), of(&actions));
    assert!(found.cascades.attributed.iter().all(|one| !one.is_guess));
}

#[tokio::test]
async fn too_few_cases_are_a_guess_and_contradicted_ones_do_not_count() {
    let few = shop(|results| iteration(results, 1, 60, &ALL_THAT_NEED_IT)).await;
    assert_eq!(
        few.causes("Users > Order > Read"),
        [("Users > Login".to_owned(), 1)].into()
    );
    assert!(few.cascades.attributed.iter().all(|one| one.is_guess));

    // `Read` works without the token in most cases.
    let open = shop(|results| {
        for thread in 1..=10 {
            let failed: &[&str] = if thread <= 2 {
                &["Login", "Read"]
            } else {
                &["Login"]
            };
            iteration(results, thread, 60, failed);
        }
    })
    .await;
    assert_eq!(open.failures["Users > Order > Read"], 2);
    assert!(open.causes("Users > Order > Read").is_empty());

    // It fails without a failed login too.
    let anyway = shop(|results| {
        for thread in 1..=10 {
            let failed: &[&str] = if thread <= 5 {
                &["Login", "Read"]
            } else {
                &["Read"]
            };
            iteration(results, thread, 60, failed);
        }
        for thread in 1..=30 {
            iteration(results, thread, 80, &["Read"]);
        }
    })
    .await;
    assert_eq!(anyway.failures["Users > Order > Read"], 40);
    assert!(anyway.causes("Users > Order > Read").is_empty());
}

#[tokio::test]
async fn the_first_failure_is_the_one() {
    // Both failed before it, for reasons of their own.
    let found = shop(|results| {
        for thread in 1..=3 {
            iteration(results, thread, 60, &["Read", "Write", "Confirm"]);
        }
    })
    .await;
    let causes = found.causes("Users > Order");
    assert_eq!(causes, [("Users > Order > Read".to_owned(), 3)].into());

    // `Confirm` sends something from `News` too, and `Login` fails before that.
    let news = r#"<HTTPSamplerProxy testname="News" enabled="true"/><hashTree>
        <RegexExtractor testname="ticket" enabled="true">
          <stringProp name="RegexExtractor.refname">ticket</stringProp>
          <stringProp name="RegexExtractor.default">none</stringProp>
        </RegexExtractor><hashTree/>
      </hashTree>"#;
    let script = SHOP.replace("/${order}", "/${order}/${ticket}").replace(
        r#"<HTTPSamplerProxy testname="News" enabled="true"/><hashTree/>"#,
        news,
    );
    let found = shop_of(&script, |results| {
        for thread in 1..=6 {
            let failed = ["Login", "News", "Read", "Write", "Confirm"];
            iteration(results, thread, 60, &failed);
        }
        for thread in 7..=30 {
            iteration(results, thread, 60, &[]);
        }
    })
    .await;
    assert!(found.cascades.outages.is_empty(), "{:?}", found.cascades);
    let causes = found.causes("Users > Order > Confirm");
    assert_eq!(causes, [("Users > Login".to_owned(), 6)].into());
}

#[tokio::test]
async fn a_user_action_only_goes_back_to_its_own_iteration() {
    let found = shop(|results| {
        // The first iteration never comes to the end of `Order`.
        let mut cut = String::new();
        iteration(&mut cut, 1, 60, &["Read"]);
        let kept = cut
            .split_inclusive('\n')
            .filter(|line| !line.contains(",Order,"));
        results.extend(kept);
        // In the next one it fails, but nothing in it does.
        let mut next = String::new();
        iteration(&mut next, 1, 80, &[]);
        for line in next.split_inclusive('\n') {
            let is_action = line.contains(",Order,");
            *results += &if is_action {
                line.replace("true", "false")
            } else {
                line.to_owned()
            };
        }
    })
    .await;
    assert_eq!(found.failures["Users > Order"], 1);
    assert!(found.causes("Users > Order").is_empty());
}

#[tokio::test]
async fn an_outage_is_three_requests_and_half_of_all_at_20_percent() {
    // Ten threads, of which so many fail. `others` run something else.
    let windows = async |requests: &[&str], threads: u32, times: u32, others: u32| {
        let found = shop(|results| {
            for thread in 1..=threads {
                let failed = if thread <= times { requests } else { &[] };
                iteration(results, thread, 60, failed);
            }
            for thread in 1..=others {
                let start = START + 60_000;
                *results += &format!("{start},10,Feed,OK,Machines 2-{thread},true\n");
            }
        })
        .await;
        found.outages()
    };
    let three = ["Search", "News", "Read"];
    assert_eq!(windows(&three, 10, 2, 0).await, [(60, 70)]);
    assert!(windows(&three, 10, 1, 0).await.is_empty(), "10% each");
    assert!(
        windows(&three, 10, 10, 3).await.is_empty(),
        "3 of 7 requests"
    );
    assert_eq!(windows(&three, 3, 3, 0).await, [(60, 70)]);
    assert!(windows(&three, 2, 2, 0).await.is_empty(), "2 samples each");
    // A cascade is no outage, however many requests it takes along.
    assert!(windows(&ALL_THAT_NEED_IT, 10, 10, 0).await.is_empty());
}

#[tokio::test]
async fn two_requests_are_no_outage() {
    let found = shop(|results| {
        for thread in 1..=10 {
            let mut one = String::new();
            iteration(&mut one, thread, 60, &["Search", "News"]);
            // Only the first three run.
            results.extend(one.split_inclusive('\n').take(3));
        }
    })
    .await;
    assert_eq!(found.failures["Users > News"], 10);
    assert!(found.cascades.outages.is_empty());
}

/// Users who wait `pause` seconds after each request, and machines that only feed. From one second
/// to another, everything fails after `waiting` seconds.
fn server(results: &mut String, pause: i64, out: std::ops::Range<i64>, waiting: i64) {
    for thread in 0..40_i64 {
        let mut second = 30 + thread % (pause + 1);
        let mut at = thread as usize;
        while second < 400 {
            let is_out = out.contains(&second);
            let elapsed = if is_out { waiting } else { 0 };
            let (label, of) = match thread {
                ..30 => (REQUESTS[at % 3], "Users"),
                _ => ("Feed", "Machines"),
            };
            let (start, elapsed_ms) = (START + second * 1_000, elapsed * 1_000 + 10);
            *results += &format!(
                "{start},{elapsed_ms},{label},OK,{of} 3-{thread},{}\n",
                !is_out
            );
            second += elapsed + pause + 1;
            at += 1;
        }
    }
}

#[tokio::test]
async fn an_outage_begins_and_ends_in_any_10_seconds() {
    for (out, expected) in [
        (90..150, (90, 150)),
        (85..125, (80, 130)),
        (105..165, (100, 170)),
        (84..95, (80, 100)),
    ] {
        let found = shop(|results| server(results, 0, out.clone(), 0)).await;
        assert_eq!(found.outages(), [expected], "{out:?}");
    }
    // While all wait 60 s for an answer, nothing starts.
    let found = shop(|results| server(results, 3, 105..285, 60)).await;
    assert_eq!(found.outages().len(), 1, "{:?}", found.outages());
    let (start, end) = found.outages()[0];
    assert!((100..=110).contains(&start), "{start}");
    assert!((230..=290).contains(&end), "{end}");
    // Two of them.
    let found = shop(|results| {
        server(results, 0, 90..120, 0);
        let mut later = String::new();
        server(&mut later, 0, 200..230, 0);
        *results += &later.replace(" 3-", " 4-");
    })
    .await;
    assert_eq!(found.outages(), [(90, 120), (200, 230)]);
}

#[tokio::test]
async fn an_outage_goes_on_when_errors_start_the_next_loop() {
    let twist = Twist {
        next_loop: true,
        ..Twist::default()
    };
    let expected = generate(Scenario::GeneralOutage, 1).expect("a scenario");
    let window = incident(expected.expected).cause_window;
    let (script, results, _) = twisted(Scenario::GeneralOutage, 1, twist).expect("a scenario");
    let found = found(&script, &[&results]).await;
    let outages = found.cascades.outages.iter().map(|one| one.window);
    let outages: Vec<_> = outages
        .map(|one| (one.start().as_millis(), one.end().as_millis()))
        .collect();
    let expected = (window.start.as_millisecond(), window.end.as_millisecond());
    assert_eq!(outages, [expected]);
}

/// Lines of `iteration` without the login.
fn without_login(iteration: &str) -> String {
    let lines = iteration.split_inclusive('\n');
    lines.filter(|line| !line.contains(",Login,")).collect()
}

#[tokio::test]
async fn a_login_at_the_start_counts_for_the_whole_thread() {
    let login = r#"<HTTPSamplerProxy testname="Login" enabled="true"/>"#;
    let (before, after) = SHOP.split_once(login).expect("a login");
    let (own, after) = after.split_once("</hashTree>").expect("its extractor");
    // The first `</hashTree>` ends what is in the login.
    let script = format!(
        r#"{before}<OnceOnlyController testname="Once" enabled="true"/><hashTree>
             {login}{own}</hashTree></hashTree>{after}"#
    );
    let first = |thread: u32| {
        let mut lines = String::new();
        let failed: &[&str] = if thread <= 6 { &ALL_THAT_NEED_IT } else { &[] };
        iteration(&mut lines, thread, 0, failed);
        lines
    };
    let mut results = "timeStamp,elapsed,label,responseMessage,threadName,success\n".to_owned();
    results.extend((1..=30).map(first));
    for second in [60, 120, 180] {
        for thread in 1..=30 {
            let failed: &[&str] = match thread {
                _ if second == 120 => &REQUESTS,
                ..=6 => &ALL_THAT_NEED_IT,
                _ => &[],
            };
            let mut lines = String::new();
            iteration(&mut lines, thread, second, failed);
            results += &without_login(&lines);
        }
    }
    let found = found(script.as_bytes(), &[results.as_bytes()]).await;
    assert_eq!(found.outages(), [(120, 130)]);
    // At the start, before the outage and after it.
    let causes = found.causes("Users > Order > Read");
    assert_eq!(causes, [("Users > Once > Login".to_owned(), 18)].into());
}

#[tokio::test]
async fn threads_of_two_files_are_not_the_same() {
    let header = "timeStamp,elapsed,label,responseMessage,threadName,success\n";
    let file = |failed: &[&str], times: u32| {
        let mut results = header.to_owned();
        for thread in 1..=30 {
            iteration(&mut results, thread, 0, &[]);
        }
        for thread in 1..=30 {
            let failed = if thread <= times { failed } else { &[] };
            iteration(&mut results, thread, 60, failed);
        }
        results
    };
    let login = file(&ALL_THAT_NEED_IT, 3);
    let read = file(&["Read"], 3);
    let results = [login.as_bytes(), read.as_bytes(), login.as_bytes()];
    let found = found(SHOP.as_bytes(), &results).await;
    assert_eq!(found.failures["Users > Order > Read"], 9);
    let causes = found.causes("Users > Order > Read");
    assert_eq!(causes, [("Users > Login".to_owned(), 6)].into());
    // Three cases are too few to tell, but six aren't.
    assert!(found.cascades.attributed.iter().all(|one| !one.is_guess));
}

#[tokio::test]
async fn every_user_action_around_a_failure_goes_under_its_cause() {
    let order = r#"<TransactionController testname="Order" enabled="true"/>"#;
    let visit =
        format!(r#"<TransactionController testname="Visit" enabled="true"/><hashTree>{order}"#);
    let script = SHOP.replace(order, &visit).replace(
        "</hashTree>\n    </hashTree>\n    <ThreadGroup testname=\"Machines\"",
        "</hashTree></hashTree>\n    </hashTree>\n    <ThreadGroup testname=\"Machines\"",
    );
    let found = shop_of(&script, |results| {
        for thread in 1..=6 {
            let mut lines = String::new();
            iteration(&mut lines, thread, 60, &ALL_THAT_NEED_IT);
            let order = lines.lines().find(|line| line.contains(",Order,"));
            let visit = order
                .expect("the row of `Order`")
                .replace(",Order,", ",Visit,");
            *results += &format!("{lines}{visit}\n");
        }
    })
    .await;
    for action in ["Users > Visit", "Users > Visit > Order"] {
        let causes = found.causes(action);
        assert_eq!(causes, [("Users > Login".to_owned(), 6)].into(), "{action}");
    }
}

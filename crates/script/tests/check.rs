//! Iterations, the self-check and the skipped requests.

mod common;

use std::collections::BTreeMap;
use std::io::Cursor;

use common::{
    Line, code, controller, csv, element, get, group, parent, paths, read, regex, script,
    transaction,
};
use redthread_core::{JtlCheck, OnError};
use redthread_ingest::jtl::{self, Settings};
use redthread_script::{Checked, Checker, Dependencies, Matcher, Script};
use redthread_testgen::{Scenario, Twist, samples, twisted};

struct Outcome {
    /// Of each row, in the order of the file. 0 for one that isn't placed.
    iterations: Vec<u64>,
    labels: Vec<String>,
    checked: Checked,
    dependencies: Dependencies,
}

fn run(script: &Script, results: &[u8]) -> Outcome {
    let dependencies = Dependencies::new(script);
    let mut matcher = Matcher::new(script);
    let mut checker = Checker::new(script, &dependencies);
    let mut labels = Vec::new();
    let mut found: BTreeMap<u64, u64> = BTreeMap::new();
    jtl::read(Cursor::new(results), &Settings::default(), |row| {
        let number = labels.len() as u64;
        labels.push(row.label.to_owned());
        checker.row(number, row);
        matcher.row(number, row, &mut |row, answer| {
            checker.answer(row, answer, &mut |placed| {
                assert!(found.insert(placed.row, placed.iteration).is_none());
            });
        });
    })
    .expect("the results should be read");
    let totals = matcher.finish(&mut |row, answer| {
        checker.answer(row, answer, &mut |placed| {
            assert!(found.insert(placed.row, placed.iteration).is_none());
        });
    });
    let iterations = (0..labels.len() as u64).map(|row| found.get(&row).copied().unwrap_or(0));
    Outcome {
        iterations: iterations.collect(),
        labels,
        checked: checker.finish(&totals.hidden),
        dependencies,
    }
}

/// `from -> to variable: failed/runs after a failure, failed/runs otherwise`.
fn counts(script: &Script, outcome: &Outcome) -> Vec<String> {
    let paths = paths(script);
    let last = |id| paths[&id].rsplit(" > ").next().expect("a name").to_owned();
    let all = outcome
        .dependencies
        .list
        .iter()
        .zip(&outcome.checked.checks);
    all.map(|(one, check)| {
        assert_eq!(one.id, check.dependency);
        let (after, otherwise) = (check.after_failure, check.after_success);
        format!(
            "{} -> {} {}: {}/{} {}/{}",
            last(one.from),
            last(one.to),
            one.variable,
            after.failed,
            after.runs,
            otherwise.failed,
            otherwise.runs
        )
    })
    .collect()
}

fn skipped(script: &Script, checked: &Checked) -> BTreeMap<String, u64> {
    let paths = paths(script);
    let skipped = checked.skipped.iter();
    skipped
        .map(|one| (paths[&one.element].clone(), one.times))
        .collect()
}

/// Labels of one thread, one per letter group: `!` in front is a failure, `T:` a transaction.
fn rows(thread: &str, labels: &[&str]) -> String {
    let lines: Vec<Line> = labels
        .iter()
        .zip(0_i64..)
        .map(|(label, at)| (at * 10, 5, label.trim_start_matches('!'), thread))
        .collect();
    let text = csv(&lines);
    let mut written = text.lines();
    let mut shown = vec![written.next().expect("a header").to_owned()];
    for (line, label) in written.zip(labels) {
        shown.push(if label.starts_with('!') {
            line.strip_suffix("true").expect("a success").to_owned() + "false"
        } else {
            line.to_owned()
        });
    }
    shown.join("\n") + "\n"
}

fn iterations(children: &[String], labels: &[&str]) -> Vec<u64> {
    let script = script(&[group("G", children)]);
    run(&script, rows("G 1-1", labels).as_bytes()).iterations
}

fn requests(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| get(name, "/", &[])).collect()
}

fn within(class: &str, properties: &str, names: &[&str]) -> String {
    element(class, class, properties, &requests(names))
}

fn with_on_error(action: &str, children: &[String]) -> Script {
    let property =
        format!("<stringProp name=\"ThreadGroup.on_sample_error\">{action}</stringProp>");
    script(&[element("ThreadGroup", "G", &property, children)])
}

#[test]
fn iterations_in_small_scripts() {
    let abc = requests(&["A", "B", "C"]);
    assert_eq!(
        iterations(&abc, &["A", "B", "C", "A", "B", "C"]),
        [1, 1, 1, 2, 2, 2]
    );
    // One that doesn't run leaves no mark, unless what follows comes earlier.
    assert_eq!(
        iterations(&abc, &["A", "C", "B", "C", "C"]),
        [1, 1, 2, 2, 3]
    );
    // Rows nobody can place are ignored.
    assert_eq!(iterations(&abc, &["A", "X", "B", "A"]), [1, 0, 1, 2]);

    let twice = "<stringProp name=\"LoopController.loops\">2</stringProp>";
    let loops = |properties: &str| {
        let [a, b, c] = ["A", "B", "C"].map(|name| get(name, "/", &[]));
        [a, element("LoopController", "Twice", properties, &[b, c])]
    };
    let labels = ["A", "B", "C", "B", "C", "A", "B", "C", "B", "C"];
    assert_eq!(
        iterations(&loops(twice), &labels),
        [1, 1, 1, 1, 1, 2, 2, 2, 2, 2]
    );
    // Nothing but the count shows where the iteration ends.
    let only = [within("LoopController", twice, &["B", "C"])];
    let labels = ["B", "C", "B", "C", "B", "C", "B", "C"];
    assert_eq!(iterations(&only, &labels), [1, 1, 1, 1, 2, 2, 2, 2]);
    // Without one, it all looks like one iteration.
    let forever = [within("WhileController", "", &["B", "C"])];
    assert_eq!(iterations(&forever, &labels), [1; 8]);
    // An inner loop starts again in each pass of the outer one.
    let nested = [element(
        "LoopController",
        "Outer",
        twice,
        &[get("A", "/", &[]), within("LoopController", twice, &["B"])],
    )];
    let labels = ["A", "B", "B", "A", "B", "B", "A", "B", "B"];
    assert_eq!(iterations(&nested, &labels), [1, 1, 1, 1, 1, 1, 2, 2, 2]);

    let mixed = [within("RandomOrderController", "", &["A", "B", "C"])];
    let labels = ["B", "A", "C", "C", "A", "B", "A"];
    assert_eq!(iterations(&mixed, &labels), [1, 1, 1, 2, 2, 2, 3]);
}

#[test]
fn transactions_have_the_iteration_of_their_requests() {
    let plain = [transaction("T", &requests(&["A", "B"])), get("C", "/", &[])];
    let labels = ["A", "B", "T:T", "C", "A", "B", "T:T"];
    assert_eq!(iterations(&plain, &labels), [1, 1, 1, 1, 2, 2, 2]);
    // With a parent sample, it comes first.
    let first = [parent("T", &requests(&["A", "B"])), get("C", "/", &[])];
    let labels = ["T:T", "A", "B", "C", "T:T", "A", "B"];
    assert_eq!(iterations(&first, &labels), [1, 1, 1, 1, 2, 2, 2]);
}

#[test]
fn an_error_can_end_the_iteration() {
    let children = [
        element("IfController", "If", "", &requests(&["A"])),
        get("B", "/", &[]),
        get("C", "/", &[]),
        get("D", "/", &[]),
    ];
    let labels = ["A", "!B", "C", "D"];
    let found = |action: &str| {
        let script = with_on_error(action, &children);
        run(&script, rows("G 1-1", &labels).as_bytes()).iterations
    };
    assert_eq!(found("continue"), [1, 1, 1, 1]);
    // The next one starts further down, because the If didn't run what is in it.
    assert_eq!(found("startnextloop"), [1, 1, 2, 2]);
}

#[test]
fn jmeter_agrees_on_every_iteration() {
    let script = Script::new(&read(samples::DEPENDENCIES_SCRIPT), &[]).expect("followed");
    let outcome = run(&script, samples::DEPENDENCIES_RESULTS);
    for (label, found) in outcome.labels.iter().zip(&outcome.iterations) {
        let (_, wanted) = label.split_once(" #").expect("an iteration");
        assert_eq!(found.to_string(), wanted, "{label}");
    }
    let counts = counts(&script, &outcome);
    let of = |start: &str| {
        let found = counts.iter().find(|one| {
            let plain = one
                .split(" #${__groovy(vars.getIteration())}")
                .collect::<String>();
            plain.starts_with(start)
        });
        let (_, counts) = found.expect(start).rsplit_once(": ").expect("counts");
        counts.to_owned()
    };
    for (dependency, expected) in [
        ("Get JSON -> Read json jsonDefault", "6/6 0/6"),
        ("Log in -> Read header token", "6/6 0/6"),
        ("Log in -> Read pre fromPre", "6/6 0/6"),
        ("Log in -> Read script fromScript", "6/6 0/6"),
        // The old value is still there.
        ("Get JSON -> Read regex keeps regexKeeps", "0/0 0/6"),
        // The second one replaces it in every third iteration.
        ("Set choice -> Read choice choice", "4/4 0/4"),
        ("Set choice again -> Read choice choice", "0/0 0/4"),
        // One thread logs in at once and the other never does.
        ("Log in once -> Read once onceToken", "12/12 0/12"),
        (
            "Log in once per loop -> Read loop once loopToken",
            "0/0 0/12",
        ),
        ("Get ticket -> Read ticket ticket", "0/0 0/6"),
    ] {
        assert_eq!(of(dependency), expected, "{dependency}");
    }
    // This request is a script. It passes the token on, and works without one.
    let paths = paths(&script);
    let contradicted: Vec<&str> = (outcome.dependencies.list.iter())
        .zip(&outcome.checked.checks)
        .filter(|(_, check)| check.result() == JtlCheck::Contradicted)
        .map(|(one, _)| paths[&one.to].as_str())
        .collect();
    let [only] = contradicted[..] else {
        panic!("{contradicted:?}");
    };
    assert!(only.contains("Make fromScript"), "{only}");
    let skipped: BTreeMap<String, u64> = skipped(&script, &outcome.checked)
        .into_iter()
        .map(|(path, times)| {
            let name = path.rsplit(" > ").next().expect("a name");
            (name.split(" #").next().expect("a name").to_owned(), times)
        })
        .collect();
    let expected = [("Read loop once", 12), ("Read ticket", 6)];
    assert_eq!(
        skipped,
        expected
            .map(|(name, times)| (name.to_owned(), times))
            .into()
    );
}

fn cascade(scenario: Scenario, twist: Twist) -> (Script, Outcome, redthread_testgen::Truth) {
    let (jmx, results, truth) = twisted(scenario, 1, twist).expect("generates");
    let script = Script::new(&read(&jmx), &[]).expect("followed");
    let outcome = run(&script, &results);
    assert_eq!(
        outcome.iterations, truth.iterations,
        "{scenario:?} {twist:?}"
    );
    (script, outcome, truth)
}

/// The dependencies on the token, by reader, and all others.
fn results(outcome: &Outcome, script: &Script) -> (BTreeMap<String, JtlCheck>, Vec<JtlCheck>) {
    let paths = paths(script);
    let mut token = BTreeMap::new();
    let mut others = Vec::new();
    for (one, check) in outcome
        .dependencies
        .list
        .iter()
        .zip(&outcome.checked.checks)
    {
        if one.variable == "token" {
            let name = paths[&one.to].rsplit(" > ").next().expect("a name");
            token.insert(name.to_owned(), check.result());
        } else {
            others.push(check.result());
        }
    }
    (token, others)
}

#[test]
fn the_login_cascade_confirms_every_dependency_on_the_token() {
    let (script, outcome, _) = cascade(Scenario::LoginCascade, Twist::default());
    let (token, _) = results(&outcome, &script);
    assert_eq!(token.len(), 5);
    assert!(
        token.values().all(|one| *one == JtlCheck::Consistent),
        "{token:?}"
    );
    assert!(outcome.checked.skipped.is_empty());
    assert_eq!(outcome.checked.without_thread, 0);

    let (_, outcome, _) = cascade(Scenario::CleanRun, Twist::default());
    let mut checks = outcome.checked.checks.iter();
    assert!(checks.all(|one| one.result() == JtlCheck::NotTested && one.after_success.runs > 0));
}

#[test]
fn a_request_that_does_not_need_its_token_contradicts() {
    let twist = Twist {
        open_account: true,
        ..Twist::default()
    };
    let (script, outcome, _) = cascade(Scenario::LoginCascade, twist);
    let (token, others) = results(&outcome, &script);
    for (reader, result) in token {
        let expected = if reader == "GET /api/me" {
            JtlCheck::Contradicted
        } else {
            JtlCheck::Consistent
        };
        assert_eq!(result, expected, "{reader}");
    }
    assert!(!others.contains(&JtlCheck::Contradicted));
}

#[test]
fn a_login_that_keeps_the_old_token_contradicts_nothing() {
    let twist = Twist {
        keeps_token: true,
        ..Twist::default()
    };
    let (script, outcome, _) = cascade(Scenario::LoginCascade, twist);
    let (token, others) = results(&outcome, &script);
    assert!(
        !token
            .values()
            .chain(&others)
            .any(|one| *one == JtlCheck::Contradicted)
    );
}

#[test]
fn what_an_error_skips_is_counted() {
    let twist = Twist {
        next_loop: true,
        ..Twist::default()
    };
    let (script, outcome, truth) = cascade(Scenario::LoginCascade, twist);
    let found = skipped(&script, &outcome.checked);
    // The five requests with the token, and their two user actions.
    assert_eq!(found.len(), 7);
    for (path, times) in found {
        assert!(times > 0);
        assert_eq!(times, truth.skipped[&path], "{path}");
    }
}

#[test]
fn a_run_in_two_files_adds_up() {
    let (jmx, results, _) =
        twisted(Scenario::LoginCascade, 1, Twist::default()).expect("generates");
    let script = Script::new(&read(&jmx), &[]).expect("followed");
    let whole = run(&script, &results).checked.checks;
    let text = String::from_utf8(results).expect("text");
    let (header, rows) = text.split_once('\n').expect("a header");
    // Each injector writes the rows of its own threads.
    let half = |odd: bool| {
        let own = rows.lines().filter(|row| {
            let thread = row.split(" 1-").nth(1).or_else(|| row.split(" 2-").nth(1));
            let number = thread
                .expect("a thread")
                .split(',')
                .next()
                .expect("a number");
            (number.parse::<u32>().expect("a number") % 2 == 1) == odd
        });
        let own: Vec<&str> = own.collect();
        assert!(!own.is_empty());
        run(
            &script,
            format!("{header}\n{}\n", own.join("\n")).as_bytes(),
        )
    };
    let (mut one, other) = (half(true).checked.checks, half(false).checked.checks);
    for (one, other) in one.iter_mut().zip(&other) {
        one.add(other);
    }
    assert_eq!(one, whole);
}

/// Login gives a token, and two requests use it.
fn shop(login: &[String]) -> [String; 3] {
    [
        get("Login", "/", login),
        get("A", "/${token}", &[]),
        get("B", "/${token}", &[]),
    ]
}

#[test]
fn nothing_is_checked_without_the_thread() {
    let script = script(&[group("G", &shop(&[regex("token", &[])]))]);
    let text = rows("G 1-1", &["!Login", "!A", "Login", "A"]).replace("threadName", "other");
    let outcome = run(&script, text.as_bytes());
    assert_eq!(outcome.checked.without_thread, 4);
    assert_eq!(outcome.iterations, [0; 4]);
    let mut checks = outcome.checked.checks.iter();
    assert!(checks.all(|one| one.after_failure.runs + one.after_success.runs == 0));
}

#[test]
fn stopping_the_thread_skips_the_rest_of_its_iteration() {
    for action in ["stopthread", "stoptest", "stoptestnow", "startnextloop"] {
        let script = with_on_error(action, &shop(&[regex("token", &[])]));
        assert_ne!(script.load[0].on_error, OnError::Continue);
        let outcome = run(
            &script,
            rows("G 1-1", &["Login", "A", "B", "!Login"]).as_bytes(),
        );
        let expected = [("G > A", 1), ("G > B", 1)];
        let expected = expected.map(|(path, times)| (path.to_owned(), times));
        assert_eq!(
            skipped(&script, &outcome.checked),
            expected.into(),
            "{action}"
        );
    }
}

#[test]
fn only_what_would_have_run_is_skipped() {
    let children = [
        get("Login", "/", &[regex("token", &[])]),
        element("IfController", "If", "", &[get("Maybe", "/${token}", &[])]),
        controller("C", &[get("Sure", "/${token}", &[])]),
        get("Alone", "/", &[]),
    ];
    let script = with_on_error("startnextloop", &children);
    let outcome = run(&script, rows("G 1-1", &["!Login", "!Login"]).as_bytes());
    let expected = [("G > C > Sure".to_owned(), 2)];
    assert_eq!(skipped(&script, &outcome.checked), expected.into());
}

#[test]
fn which_run_a_request_is_compared_with() {
    let found = |children: &[String], labels: &[&str]| {
        let script = script(&[group("G", children)]);
        counts(&script, &run(&script, rows("G 1-1", labels).as_bytes()))
    };
    // Not one from the iteration before.
    assert_eq!(
        found(
            &shop(&[regex("token", &[])]),
            &["Login", "A", "!B", "!Login", "!A", "A", "B"]
        ),
        ["Login -> A token: 1/1 0/1", "Login -> B token: 0/0 1/1"]
    );
    // Except when it doesn't run in each iteration.
    let once = [
        element(
            "OnceOnlyController",
            "Once",
            "",
            &[get("Login", "/", &[regex("token", &[])])],
        ),
        get("A", "/${token}", &[]),
    ];
    assert_eq!(
        found(&once, &["!Login", "!A", "!A", "!A"]),
        ["Login -> A token: 3/3 0/0"]
    );
    // An old value only helps when there is one.
    let keeps = shop(&[regex("token", &[("RegexExtractor.default", "")])]);
    assert_eq!(
        found(&keeps, &["!Login", "!A", "Login", "A", "!Login", "A"])[0],
        "Login -> A token: 1/1 0/1"
    );
    // The value of the first one is gone once the second one has run.
    let two = [
        get("First", "/", &[regex("x", &[])]),
        element(
            "IfController",
            "If",
            "",
            &[get("Second", "/", &[regex("x", &[])])],
        ),
        get("A", "/${x}", &[]),
    ];
    assert_eq!(
        found(&two, &["!First", "Second", "A", "First", "A"]),
        ["First -> A x: 0/0 0/1", "Second -> A x: 0/0 0/1"]
    );
    // A script passes the login's value on, and doesn't replace it.
    let passed = [
        get("Login", "/", &[regex("token", &[])]),
        code("JSR223Sampler", "vars.put('h', vars.get('token'))"),
        get("A", "/${h}", &[]),
    ];
    assert_eq!(
        found(&passed, &["!Login", "Script", "!A"])[1..],
        ["Login -> A h: 1/1 0/0", "Script -> A h: 0/0 1/1"]
    );
}

fn looped(times: &str, children: &[String]) -> String {
    let count = format!("<stringProp name=\"LoopController.loops\">{times}</stringProp>");
    element("LoopController", "Loop", &count, children)
}

#[test]
fn a_loop_count_from_the_command_line_is_not_the_limit() {
    let children = [
        get("Login", "/", &[regex("token", &[])]),
        looped("${__P(loops,1)}", &[get("A", "/${token}", &[])]),
    ];
    let script = script(&[group("G", &children)]);
    let labels = ["!Login", "!A", "!A", "!A", "Login", "A", "A", "A"];
    let outcome = run(&script, rows("G 1-1", &labels).as_bytes());
    assert_eq!(outcome.iterations, [1, 1, 1, 1, 2, 2, 2, 2]);
    assert_eq!(counts(&script, &outcome), ["Login -> A token: 3/3 0/3"]);
}

#[test]
fn a_request_that_renews_what_it_reads() {
    let next = get("Next", "/${cur}", &[regex("cur", &[])]);
    let children = [
        get("Start", "/", &[regex("cur", &[])]),
        looped("4", &[next]),
    ];
    let script = script(&[group("G", &children)]);
    let failed = ["!Start", "!Next", "Next", "Next", "Next"];
    let worked = ["Start", "Next", "Next", "!Next", "!Next"];
    let labels = [failed, failed, worked].concat();
    let outcome = run(&script, rows("G 1-1", &labels).as_bytes());
    // Only the first page needs the start.
    assert_eq!(counts(&script, &outcome), ["Start -> Next cur: 2/2 0/1"]);
}

/// A Flow Control Action with a script. JMeter writes no row for it.
fn action(script: &str) -> String {
    let script = code("JSR223PreProcessor", script);
    element("TestAction", "Action", "", &[script])
}

#[test]
fn a_value_passed_on_without_a_row() {
    let login = |name| get(name, "/", &[regex("token", &[])]);
    let pass = || action("vars.put('auth', vars.get('token'))");
    let children = [
        element("OnceOnlyController", "Once", "", &[login("Login"), pass()]),
        element("IfController", "If", "", &[login("Refresh"), pass()]),
        get("A", "/${auth}", &[]),
    ];
    let script = script(&[group("G", &children)]);
    let labels = ["!Login", "!A", "Refresh", "A", "A", "A"];
    let found = counts(&script, &run(&script, rows("G 1-1", &labels).as_bytes()));
    let last = found.iter().filter(|one| one.contains(" -> A "));
    let last: Vec<&str> = last.map(String::as_str).collect();
    let expected = ["Login -> A auth: 1/1 0/0", "Refresh -> A auth: 0/0 0/3"];
    assert_eq!(last, expected);
}

#[test]
fn what_already_ran_or_never_has_a_row_is_not_skipped() {
    let found = |children: &[String], labels: &[&str]| {
        let script = with_on_error("startnextloop", &[looped("2", children)]);
        let outcome = run(&script, rows("G 1-1", labels).as_bytes());
        skipped(&script, &outcome.checked)
    };
    let login = || get("Login", "/", &[regex("token", &[])]);
    let user = || get("A", "/${token}", &[]);
    let one = |path: &str| BTreeMap::from([(path.to_owned(), 1)]);
    assert!(found(&[login(), user()], &["Login", "A", "!Login"]).is_empty());
    assert_eq!(found(&[login(), user()], &["!Login"]), one("G > Loop > A"));
    // The results have only the parent, so nobody knows about the request in it.
    let hidden = [login(), parent("T", &[user()])];
    assert!(found(&hidden, &["Login", "T:T", "!Login"]).is_empty());
    let labels = ["Login", "T:T", "Login", "T:T", "!Login"];
    assert_eq!(found(&hidden, &labels), one("G > Loop > T"));
    let silent = [login(), action("vars.put('auth', vars.get('token'))")];
    assert!(found(&silent, &["!Login"]).is_empty());
}

#[test]
fn a_loop_around_a_mixed_order_starts_it_again() {
    let mixed = within("RandomOrderController", "", &["A", "B"]);
    let labels = ["A", "B", "B", "A", "B", "A", "A", "B"];
    let found = iterations(&[looped("2", &[mixed])], &labels);
    assert_eq!(found, [1, 1, 1, 1, 2, 2, 2, 2]);
}

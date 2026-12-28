//! Which element each result came from. Expected values are written by hand, or are the truth
//! that `testgen` keeps for each row it makes.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

use common::*;
use redthread_core::{ElementKind, ScriptElement};
use redthread_ingest::jtl;
use redthread_script::{Match, Matcher, Reason, Script};
use redthread_testgen::{Layout, Scenario, Variant, elements, generate, results, samples};

fn sample() -> Script {
    let (name, included) = samples::INCLUDED;
    Script::new(&read(samples::SCRIPT), &[(name.to_owned(), read(included))])
        .expect("the sample is sound")
}

fn scenario(scenario: Scenario, layout: Layout) -> Result<(), Box<dyn std::error::Error>> {
    let script = Script::new(&read(&generate(scenario, 3)?.script), &[])?;
    let paths = paths(&script);
    // Names that several requests have, or that another one's variables can give.
    let ambiguous = |label: &str, kind: bool| {
        let fits = |one: &&ScriptElement| {
            one.enabled
                && matches!(one.kind, ElementKind::Transaction { .. }) == kind
                && (one.name == label
                    || one.name.split_once("${").is_some_and(|(before, after)| {
                        let after = after.split_once('}').map_or("", |(_, after)| after);
                        label.starts_with(before) && label.ends_with(after)
                    }))
        };
        script.elements.iter().filter(fits).count() > 1
    };
    let variant = Variant {
        layout,
        ..Variant::default()
    };
    let (answers, totals) = run(&script, &results(scenario, 3, &variant)?);
    let truth = elements(scenario, 3)?;
    assert_eq!(answers.len(), truth.len());
    let mut wrong: BTreeMap<String, u64> = BTreeMap::new();
    let mut products = BTreeMap::new();
    for ((label, answer), truth) in answers.iter().zip(&truth) {
        let id = match answer {
            Match::Matched(id) | Match::Guessed(id) => {
                let is_transaction = |one: &ScriptElement| {
                    one.id == *id && matches!(one.kind, ElementKind::Transaction { .. })
                };
                let kind = script.elements.iter().any(is_transaction);
                let guessed = matches!(answer, Match::Guessed(_));
                assert_eq!(guessed, ambiguous(label, kind), "{label}");
                id
            }
            Match::Unmatched(reason) => panic!("{label}: {reason:?}"),
        };
        if paths[id] != *truth {
            *wrong
                .entry(format!("{label}: {}, not {truth}", paths[id]))
                .or_default() += 1;
        }
        if label.starts_with("Get product ") {
            products.entry(label.as_str()).or_insert(*id);
        }
    }
    assert_eq!(wrong, BTreeMap::new());
    assert_eq!(totals.hidden, []);
    assert_eq!(products.len(), 50);
    let different: HashSet<_> = products.values().collect();
    assert_eq!(different.len(), 1);
    Ok(())
}

#[test]
fn every_row_of_the_clean_run() {
    scenario(Scenario::CleanRun, Variant::default().layout).unwrap();
}

#[test]
fn every_row_of_the_clean_run_in_xml() {
    scenario(Scenario::CleanRun, Layout::Xml).unwrap();
}

#[test]
fn every_row_of_the_login_cascade() {
    scenario(Scenario::LoginCascade, Variant::default().layout).unwrap();
}

#[test]
fn every_row_of_the_login_cascade_in_xml() {
    scenario(Scenario::LoginCascade, Layout::Xml).unwrap();
}

/// The rows of each element of the script that JMeter ran: two buyers, twice each. Counted by
/// hand from `structure.jmx`. `~` marks the names that several elements can give.
const RAN: [(&str, u64); 33] = [
    ("Prepare", 4),
    ("Log in (module) > T10_Log in", 4),
    ("Log in (module) > T10_Log in > GET /login", 4),
    ("Log in (module) > T10_Log in > POST /login", 4),
    ("Search (include) > T15_Search", 4),
    ("Search (include) > T15_Search > GET /suggest?q=${id}", 4),
    ("~Search (include) > T15_Search > GET /ping", 4),
    ("Basket (module) > Basket > GET /basket", 4),
    ("Basket (module) > Basket > T40_Fill basket", 4),
    (
        "Basket (module) > Basket > T40_Fill basket > POST /basket",
        4,
    ),
    ("T20_Order", 4),
    ("T20_Order > GET /order/${id}", 4),
    ("T20_Order > T21_Pay", 4),
    ("T20_Order > T21_Pay > POST /pay", 4),
    ("T20_Order > T22_Confirm", 4),
    ("T20_Order > T22_Confirm > POST /confirm", 4),
    ("T20_Order > Afterwards > GET /moved", 4),
    ("T30_Browse", 4),
    // `id` is 101, then 102. The request after them is always `Item 101`.
    ("~T30_Browse > Item ${id}", 2),
    ("T30_Browse > Item ${id}", 2),
    ("~T30_Browse > Item ${id} details", 4),
    ("~T30_Browse > Item 101", 4),
    ("~T30_Browse > Twice > GET /ping", 8),
    ("Search", 4),
    ("Search > Search", 4),
    ("~Search > GET /ping", 4),
    ("Thread ${__threadNum} of ${__P(who,buyers)}", 4),
    ("~${anything}", 4),
    ("setUp - Warm up > GET /warm-up", 1),
    ("tearDown - Clean up > GET /clean-up", 1),
    // Never run.
    ("T30_Browse > Never true > GET /never", 0),
    ("Log in (module) > T10_Log in > GET /captcha", 0),
    ("T90_Switched off", 0),
];

fn ran(results: &[u8]) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    for path in found(&sample(), results) {
        *counts
            .entry(path.replace("TG_01 - Buyers > ", ""))
            .or_default() += 1;
    }
    counts
}

#[test]
fn what_jmeter_ran_goes_to_its_elements() {
    let expected: BTreeMap<String, u64> = RAN
        .iter()
        .filter(|(_, rows)| *rows > 0)
        .map(|(path, rows)| ((*path).to_owned(), *rows))
        .collect();
    assert_eq!(ran(samples::RESULTS), expected);
    assert_eq!(ran(samples::RESULTS_XML), expected);
}

#[test]
fn requests_left_out_of_the_results_are_hidden_not_missing() {
    let script = sample();
    let paths = paths(&script);
    let (_, totals) = run(&script, samples::RESULTS_WITHOUT_SUBRESULTS);
    let hidden: Vec<String> = totals
        .hidden
        .iter()
        .map(|id| paths[id].replace("TG_01 - Buyers > ", ""))
        .collect();
    assert_eq!(
        hidden,
        [
            "Basket (module) > Basket > T40_Fill basket > POST /basket",
            "T20_Order > GET /order/${id}",
            "T20_Order > T21_Pay > POST /pay",
            "T20_Order > T22_Confirm",
            "T20_Order > T22_Confirm > POST /confirm",
            "T20_Order > Afterwards > GET /moved",
        ]
    );
}

const T: &str = "Buyers 1-1";

#[test]
fn a_shared_name_goes_to_the_transaction_around_it() {
    let ping = || request("ping");
    let script = script(&[group(
        "Buyers",
        &[
            transaction("A", &[ping()]),
            transaction("B", &[ping()]),
            parent("C", &[ping()]),
            ping(),
        ],
    )]);
    // The second round leaves out A, as after an error that ends the iteration.
    let file = csv(&[
        (0, 5, "ping", T),
        (0, 5, "T:A", T),
        (10, 5, "ping", T),
        (10, 5, "T:B", T),
        (20, 5, "T:C", T),
        (20, 5, "ping", T),
        (30, 5, "ping", T),
        (40, 5, "ping", T),
        (40, 5, "T:B", T),
        (50, 5, "T:C", T),
        (50, 5, "ping", T),
        (60, 5, "ping", T),
    ]);
    assert_eq!(
        found(&script, file.as_bytes()),
        [
            "~Buyers > A > ping",
            "Buyers > A",
            "~Buyers > B > ping",
            "Buyers > B",
            "Buyers > C",
            "~Buyers > C > ping",
            "~Buyers > ping",
            "~Buyers > B > ping",
            "Buyers > B",
            "Buyers > C",
            "~Buyers > C > ping",
            "~Buyers > ping",
        ]
    );
}

#[test]
fn a_shared_name_without_a_transaction_follows_the_script() {
    let script = script(&[group(
        "Buyers",
        &[
            request("ping"),
            request("a"),
            request("ping"),
            request("b"),
            controller("Last", &[request("ping")]),
        ],
    )]);
    let round = ["ping", "a", "ping", "b", "ping"];
    let mut lines = Vec::new();
    for (at, label) in round.iter().chain(&round).enumerate() {
        lines.push((at as i64 * 10, 5, *label, T));
    }
    let paths = found(&script, csv(&lines).as_bytes());
    // Three have the same name, so the last one shows best that they are told apart.
    assert_eq!(paths[4], "~Buyers > Last > ping");
    assert_eq!(paths[5], "~Buyers > ping");
    assert_eq!(paths[9], "~Buyers > Last > ping");
    let (answers, _) = run(&script, csv(&lines).as_bytes());
    assert_ne!(answers[0].1, answers[2].1);
    assert_eq!(answers[0].1, answers[5].1);
    assert_eq!(answers[2].1, answers[7].1);
}

#[test]
fn the_same_name_twice_in_a_row() {
    let script = script(&[group(
        "Buyers",
        &[request("ping"), request("ping"), request("a")],
    )]);
    let round = ["ping", "ping", "a", "ping", "ping", "a"];
    let lines: Vec<Line> = round.iter().map(|label| (0, 5, *label, T)).collect();
    let (answers, _) = run(&script, csv(&lines).as_bytes());
    let ping: Vec<Match> = [1, 2]
        .map(|at| Match::Guessed(script.elements[at].id))
        .into();
    assert_eq!([answers[0].1, answers[1].1][..], ping);
    assert_eq!([answers[3].1, answers[4].1][..], ping);
}

#[test]
fn threads_do_not_disturb_each_other() {
    let script = script(&[group(
        "Buyers",
        &[
            transaction("A", &[request("ping")]),
            transaction("B", &[request("ping")]),
        ],
    )]);
    let file = csv(&[
        (0, 50, "ping", "Buyers 1-1"),
        (10, 5, "ping", "Buyers 1-2"),
        (10, 5, "T:A", "Buyers 1-2"),
        (20, 5, "ping", "Buyers 1-2"),
        (0, 50, "T:A", "Buyers 1-1"),
        (20, 5, "T:B", "Buyers 1-2"),
    ]);
    assert_eq!(
        found(&script, file.as_bytes()),
        [
            "~Buyers > A > ping",
            "~Buyers > A > ping",
            "Buyers > A",
            "~Buyers > B > ping",
            "Buyers > A",
            "Buyers > B",
        ]
    );
}

#[test]
fn names_with_variables() {
    let script = script(&[group(
        "Buyers",
        &[
            request("Item ${id}"),
            request("Item ${id} of ${__P(shop,${name})}"),
            request("Item 7"),
            request("${label}"),
            request("GET /pay?token=abc&x=1"),
        ],
    )]);
    let label = |label| found(&script, csv(&[(0, 5, label, T)]).as_bytes()).remove(0);
    assert_eq!(label("Item 5"), "Buyers > Item ${id}");
    // Both can give it, so the order of the script decides.
    let file = csv(&[(0, 5, "Item 7", T), (10, 5, "Item 7", T)]);
    assert_eq!(
        found(&script, file.as_bytes()),
        ["~Buyers > Item ${id}", "~Buyers > Item 7"]
    );
    assert_eq!(
        label("Item 5 of north"),
        "~Buyers > Item ${id} of ${__P(shop,${name})}"
    );
    assert_eq!(label("Anything else"), "~Buyers > ${label}");
    // The token is gone from the script and still in the results.
    assert_eq!(
        label("GET /pay?token=abc&x=1"),
        "Buyers > GET /pay?token=«removed»&x=1"
    );
}

#[test]
fn the_thread_name_gives_the_group() {
    let script = script(&[
        group("Buyers", &[request("ping")]),
        group("Sellers", &[request("ping"), request("sell")]),
        group("Sellers", &[request("ping")]),
        group("${kind} users", &[request("ping")]),
        element("!ThreadGroup", "Off", "", &[request("ping")]),
        element(
            "SetupThreadGroup",
            "Sellers",
            "",
            &[controller("Before", &[request("ping")])],
        ),
    ]);
    let ping = |thread: &str| found(&script, csv(&[(0, 5, "ping", thread)]).as_bytes()).remove(0);
    assert_eq!(ping("Buyers 1-12"), "Buyers > ping");
    assert_eq!(ping("10.0.0.7-Buyers 1-12"), "Buyers > ping");
    assert_eq!(
        ping("node-a.example.test:1099-Buyers 1-12"),
        "Buyers > ping"
    );
    assert_eq!(ping("Sellers 2-1"), "Sellers > ping");
    // Numbers start again in each stage, so this can be the setUp group too.
    assert!(ping("Sellers 1-1").ends_with("Sellers > Before > ping"));
    assert_eq!(ping("angry users 4-1"), "${kind} users > ping");
    // Named by a script, without JMeter's numbers.
    assert_eq!(ping("Buyers"), "Buyers > ping");
    assert_eq!(ping("Off 1-1"), "UnknownGroup");
    assert_eq!(ping("Nobody 1-1"), "UnknownGroup");

    let matcher = Matcher::new(&script);
    assert_eq!(matcher.injector("10.0.0.7-Buyers 1-12"), Some("10.0.0.7"));
    let named = matcher.injector("node-a.example.test:1099-Sellers 2-1");
    assert_eq!(named, Some("node-a.example.test:1099"));
    for none in ["Buyers 1-12", "Buyers", "Nobody 1-1", "node-a-Nobody 1-1"] {
        assert_eq!(matcher.injector(none), None, "{none}");
    }
}

#[test]
fn a_transaction_and_a_request_with_the_same_name() {
    let script = script(&[group(
        "Buyers",
        &[transaction("Search", &[request("Search")])],
    )]);
    let file = csv(&[(0, 5, "Search", T), (0, 5, "T:Search", T)]);
    assert_eq!(
        found(&script, file.as_bytes()),
        ["Buyers > Search > Search", "Buyers > Search"]
    );
    // Without the message nothing says which is which, but one is around the other.
    let file = format!(
        "timeStamp,elapsed,label,threadName,success\n{0},5,Search,{T},true\n{0},7,Search,{T},true\n",
        1_770_000_000_000_i64
    );
    assert_eq!(
        found(&script, file.as_bytes()),
        ["~Buyers > Search > Search", "~Buyers > Search"]
    );
}

#[test]
fn transactions_with_the_same_name() {
    let script = script(&[group(
        "Buyers",
        &[
            transaction("Shop", &[request("login")]),
            transaction("Shop", &[request("pay")]),
        ],
    )]);
    let elements = |lines: &[Line]| {
        let (answers, _) = run(&script, csv(lines).as_bytes());
        let place = |(_, answer): &(String, Match)| {
            let (Match::Matched(id) | Match::Guessed(id)) = answer else {
                panic!("{answer:?}")
            };
            script.elements.iter().position(|one| one.id == *id)
        };
        answers.iter().filter_map(place).collect::<Vec<_>>()
    };
    let (first, login, second, pay) = (1, 2, 3, 4);
    let lines = [
        (0, 5, "login", T),
        (0, 5, "T:Shop", T),
        (10, 5, "pay", T),
        (10, 5, "T:Shop", T),
    ];
    assert_eq!(elements(&lines), [login, first, pay, second]);
    assert_eq!(elements(&lines[2..]), [pay, second]);
    // The second one ran without its request.
    let lines = [
        (0, 5, "login", T),
        (0, 5, "T:Shop", T),
        (10, 0, "T:Shop", T),
    ];
    assert_eq!(elements(&lines), [login, first, second]);
}

#[test]
fn a_transaction_in_one_of_the_same_name() {
    let nested = |kind: fn(&str, &[String]) -> String, lines: &[Line]| {
        let inner = kind("Shop", &[request("ping")]);
        let script = script(&[group("Buyers", &[kind("Shop", &[inner])])]);
        found(&script, csv(lines).as_bytes())
    };
    let ping = (0, 5, "ping", T);
    assert_eq!(
        nested(
            transaction,
            &[ping, (0, 5, "T:Shop", T), (0, 6, "T:Shop", T)]
        ),
        [
            "Buyers > Shop > Shop > ping",
            "~Buyers > Shop > Shop",
            "~Buyers > Shop"
        ]
    );
    assert_eq!(
        nested(parent, &[(0, 6, "T:Shop", T), (0, 5, "T:Shop", T), ping]),
        [
            "~Buyers > Shop",
            "~Buyers > Shop > Shop",
            "Buyers > Shop > Shop > ping"
        ]
    );
}

#[test]
fn one_of_two_transactions_has_a_parent_sample() {
    let script = script(&[group(
        "Buyers",
        &[
            parent("Shop", &[request("ping")]),
            controller("Then", &[transaction("Shop", &[request("ping")])]),
        ],
    )]);
    let file = csv(&[(0, 5, "ping", T), (0, 5, "T:Shop", T)]);
    assert_eq!(
        found(&script, file.as_bytes()),
        ["~Buyers > Then > Shop > ping", "~Buyers > Then > Shop"]
    );
}

#[test]
fn a_request_outside_the_transaction_around_it() {
    let script = script(&[group(
        "Buyers",
        &[
            transaction("A", &[request("ping")]),
            controller("Alone", &[request("ping")]),
            transaction("B", &[request("x")]),
        ],
    )]);
    // It took no time, so it could be in B too.
    let file = csv(&[(0, 0, "ping", T), (0, 5, "x", T), (0, 5, "T:B", T)]);
    assert_eq!(found(&script, file.as_bytes())[0], "~Buyers > Alone > ping");
}

#[test]
fn rows_without_a_thread_name() {
    let script = script(&[group(
        "Buyers",
        &[
            request("Item ${id}"),
            request("Item ${id} details"),
            request("a"),
        ],
    )]);
    let file = csv(&[
        (0, 5, "Item 5 details", ""),
        (0, 5, "Item 5", ""),
        (0, 5, "a", ""),
        (0, 5, "b", ""),
    ]);
    assert_eq!(
        found(&script, file.as_bytes()),
        [
            "~Buyers > Item ${id} details",
            "Buyers > Item ${id}",
            "Buyers > a",
            "UnknownName"
        ]
    );
}

#[test]
fn very_long_labels_are_cut_in_the_list() {
    let script = script(&[group("Buyers", &[request("a")])]);
    let long = "é".repeat(5_000);
    let thread = format!("Buyers {long} 1-1");
    let file = csv(&[(0, 5, long.as_str(), T), (0, 5, "a", thread.as_str())]);
    let (answers, totals) = run(&script, file.as_bytes());
    assert_eq!(totals.unmatched_labels[0].label.len(), 1_000);
    // A thread name of that length is ignored.
    assert!(matches!(answers[1].1, Match::Matched(_)));
}

#[test]
fn the_closest_name_after_a_thousand_others() {
    let mut requests = vec![request("a${x}"); 1_200];
    requests.push(request("abc${x}"));
    let script = script(&[group("Buyers", &requests)]);
    let file = csv(&[(0, 5, "abcd", T)]);
    assert_eq!(found(&script, file.as_bytes()), ["~Buyers > abc${x}"]);
}

#[test]
fn what_fits_nothing_is_listed_with_its_reason() {
    let script = script(&[
        group(
            "Buyers",
            &[
                request("a"),
                transaction("Pay", &[request("pay")]),
                element("!HTTPSamplerProxy", "old", "", &[]),
            ],
        ),
        group("Sellers", &[request("sell")]),
    ]);
    let file = csv(&[
        (0, 5, "a", T),
        (0, 5, "sell", T),
        (0, 5, "old", T),
        (0, 5, "Pay", T),
        (0, 5, "zzz", T),
        (0, 5, "zzz", T),
        (0, 5, "a", "Nobody 1-1"),
    ]);
    let (_, totals) = run(&script, file.as_bytes());
    assert_eq!(
        (totals.matched, totals.guessed, totals.unmatched),
        (1, 0, 6)
    );
    let listed: Vec<(&str, Reason, u64)> = totals
        .unmatched_labels
        .iter()
        .map(|one| (one.label.as_str(), one.reason, one.rows))
        .collect();
    assert_eq!(
        listed,
        [
            ("zzz", Reason::UnknownName, 2),
            ("Pay", Reason::OtherKind, 1),
            ("a", Reason::UnknownGroup, 1),
            ("old", Reason::Disabled, 1),
            ("sell", Reason::OtherGroup, 1),
        ]
    );
    assert_eq!(totals.unlisted, 0);
}

#[test]
fn the_list_of_unmatched_labels_stops_at_a_thousand() {
    let script = script(&[group("Buyers", &[request("a")])]);
    let labels: Vec<String> = (0..1_500).map(|number| format!("x{number}")).collect();
    let mut lines: Vec<Line> = labels
        .iter()
        .map(|label| (0, 5, label.as_str(), T))
        .collect();
    lines.push((0, 5, "x0", T));
    let (_, totals) = run(&script, csv(&lines).as_bytes());
    assert_eq!(totals.unmatched_labels.len(), 1_000);
    assert_eq!(totals.unmatched_labels[0].rows, 2);
    assert_eq!((totals.unmatched, totals.unlisted), (1_501, 500));
}

/// A new token in each row would otherwise push every other label out of the list.
#[test]
fn labels_are_counted_without_their_credentials() {
    let script = script(&[group("Buyers", &[request("a")])]);
    let mut labels: Vec<String> = (0..1_500).map(|n| format!("/x?token=t{n}")).collect();
    labels.extend((0..2).map(|n| format!("/cart;jsessionid=1A2B{n}?item=5")));
    labels.push("/checkout".to_owned());
    let lines: Vec<Line> = labels
        .iter()
        .map(|label| (0, 5, label.as_str(), T))
        .collect();
    let (_, totals) = run(&script, csv(&lines).as_bytes());
    let listed: Vec<_> = totals
        .unmatched_labels
        .iter()
        .map(|one| (one.label.as_str(), one.rows))
        .collect();
    assert_eq!(
        listed,
        [
            ("/x?token=«removed»", 1_500),
            ("/cart;jsessionid=«removed»?item=5", 2),
            ("/checkout", 1),
        ]
    );
    assert_eq!(totals.unlisted, 0);
}

#[test]
fn a_thread_that_never_ends_a_transaction_is_not_held_forever() {
    let script = script(&[group(
        "Buyers",
        &[
            transaction("A", &[request("ping")]),
            transaction("B", &[request("ping")]),
        ],
    )]);
    let lines: Vec<Line> = (0..5_000).map(|at| (at, 1, "ping", T)).collect();
    let mut matcher = Matcher::new(&script);
    let (mut read, mut answered) = (0, 0);
    jtl::read(Cursor::new(csv(&lines)), &jtl::Settings::default(), |row| {
        matcher.row(read, row, &mut |_, _| answered += 1);
        read += 1;
        assert!(read - answered <= 256);
    })
    .unwrap();
    assert_eq!(matcher.finish(&mut |_, _| ()).guessed, 5_000);
}

#[test]
fn a_normal_transaction_in_a_parent_sample() {
    let script = script(&[group(
        "Buyers",
        &[
            request("a"),
            controller("Maybe", &[request("ping")]),
            parent("T", &[transaction("t", &[request("ping")])]),
        ],
    )]);
    // JMeter writes the inner one without a thread name.
    let file = csv(&[
        (0, 5, "a", T),
        (10, 5, "T:t", ""),
        (10, 5, "T:T", T),
        (10, 5, "ping", T),
    ]);
    assert_eq!(
        found(&script, file.as_bytes()),
        [
            "Buyers > a",
            "Buyers > T > t",
            "Buyers > T",
            "~Buyers > T > t > ping"
        ]
    );
}

#[test]
fn a_request_that_ends_after_its_parent_sample() {
    let script = script(&[group(
        "Buyers",
        &[
            parent("C", &[request("x"), request("ping")]),
            controller("Then", &[request("ping")]),
        ],
    )]);
    let file = csv(&[
        (0, 20, "T:C", T),
        (0, 10, "x", T),
        (10, 11, "ping", T),
        (21, 5, "ping", T),
    ]);
    assert_eq!(
        found(&script, file.as_bytes())[2..],
        ["~Buyers > C > ping", "~Buyers > Then > ping"]
    );
}

#[test]
fn more_threads_than_are_remembered() {
    let ping = |name: &str| transaction(name, &[request("ping")]);
    let script = script(&[group("Buyers", &[ping("A"), ping("B")])]);
    let threads: Vec<String> = (0..100_100).map(|one| format!("Buyers 1-{one}")).collect();
    let lines: Vec<Line> = threads
        .iter()
        .map(|thread| (0, 5, "ping", thread.as_str()))
        .collect();
    let (_, totals) = run(&script, csv(&lines).as_bytes());
    assert_eq!(totals.guessed, 100_100);
}

#[test]
fn more_labels_than_are_remembered() {
    let script = script(&[group("Buyers", &vec![request("a${x}"); 1_000])]);
    let labels: Vec<String> = (0..1_500).map(|one| format!("a{one}")).collect();
    let lines: Vec<Line> = labels
        .iter()
        .map(|label| (0, 5, label.as_str(), T))
        .collect();
    let (_, totals) = run(&script, csv(&lines).as_bytes());
    assert_eq!(totals.guessed, 1_500);
}

#[test]
fn thread_names_that_mean_many_different_groups() {
    let letters = || ('a'..='z').chain('A'..='Z');
    let groups: Vec<String> = letters()
        .map(|one| group(&format!("${{x}}{one}${{y}}"), &[request("ping")]))
        .collect();
    let script = script(&groups);
    let threads: Vec<String> = letters()
        .flat_map(|one| letters().map(move |two| (one, two)))
        .map(|(one, two)| format!("{one}{two}"))
        .collect();
    let lines: Vec<Line> = threads
        .iter()
        .map(|thread| (0, 5, "ping", thread.as_str()))
        .collect();
    let (_, totals) = run(&script, csv(&lines).as_bytes());
    assert_eq!((totals.matched, totals.guessed), (52, 2_652));
}

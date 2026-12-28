//! Who needs whom, on small scripts, on the login cascade and on the script that JMeter ran.

mod common;

use std::collections::{BTreeSet, HashSet};

use common::{code, element, get, group, paths, read, regex, script, text, transaction};
use redthread_core::{ElementId, Provenance};
use redthread_script::{Dependencies, Effect, Script};
use redthread_testgen::{Scenario, Twist, samples, twisted};

fn last_name(path: &str) -> String {
    let name = path.rsplit(" > ").next().expect("a name");
    name.split(" #").next().expect("a name").to_owned()
}

/// `from -> to variable`, with a `~` for a guess, sorted.
fn needs(script: &Script) -> Vec<String> {
    let paths = paths(script);
    let mut found: Vec<String> = Dependencies::new(script)
        .list
        .iter()
        .map(|one| {
            let guess = if one.provenance == Provenance::Pattern {
                "~"
            } else {
                ""
            };
            let (from, to) = (last_name(&paths[&one.from]), last_name(&paths[&one.to]));
            format!("{guess}{from} -> {to} {}", one.variable)
        })
        .collect();
    found.sort();
    found
}

fn without_source(script: &Script) -> Vec<String> {
    let paths = paths(script);
    Dependencies::new(script)
        .without_source
        .iter()
        .map(|one| format!("{} {}", last_name(&paths[&one.element]), one.variable))
        .collect()
}

fn check(rule: &str, children: &[String], expected: &[&str], missing: &[&str]) {
    let script = script(&[group("G", children)]);
    assert_eq!(needs(&script), expected, "{rule}");
    assert_eq!(without_source(&script), missing, "{rule}");
}

fn sets(name: &str, variable: &str) -> String {
    get(name, "/", &[regex(variable, &[])])
}

/// A failed one leaves the old value.
fn keeps(name: &str, variable: &str) -> String {
    get(
        name,
        "/",
        &[regex(variable, &[("RegexExtractor.default", "")])],
    )
}

fn reads(name: &str, variable: &str) -> String {
    get(name, &format!("/${{{variable}}}"), &[])
}

fn within(class: &str, children: &[String]) -> String {
    element(class, class, "", children)
}

#[test]
fn the_nearest_one_that_surely_replaces_the_value() {
    check(
        "hides the ones before",
        &[sets("A", "x"), sets("B", "x"), reads("R", "x")],
        &["B -> R x"],
        &[],
    );
    check(
        "but not when it can leave the old value",
        &[
            sets("A", "x"),
            sets("B", "x"),
            keeps("C", "x"),
            reads("R", "x"),
        ],
        &["B -> R x", "C -> R x"],
        &[],
    );
    for class in [
        "IfController",
        "OnceOnlyController",
        "SwitchController",
        "ThroughputController",
        "WhileController",
        "RandomController",
        "InterleaveControl",
        "SomePluginController",
    ] {
        check(
            class,
            &[
                sets("A", "x"),
                within(class, &[sets("B", "x"), reads("In", "x")]),
                reads("R", "x"),
            ],
            &["A -> R x", "B -> In x", "B -> R x"],
            &[],
        );
    }
    for class in [
        "GenericController",
        "TransactionController",
        "LoopController",
        "RandomOrderController",
        "CriticalSectionController",
    ] {
        check(
            class,
            &[
                sets("A", "x"),
                within(class, &[sets("B", "x")]),
                reads("R", "x"),
            ],
            &["B -> R x"],
            &[],
        );
    }
    check(
        "a function or a script that replaces it",
        &[
            sets("A", "x"),
            get("F", "/${__Random(1,9,x)}", &[]),
            reads("R", "x"),
            sets("B", "y"),
            get(
                "P",
                "/${y}",
                &[code("JSR223PreProcessor", "vars.put('y', '1')")],
            ),
        ],
        &[],
        &[],
    );
    check(
        "names that come with it",
        &[
            get(
                "A",
                "/",
                &[regex("ids", &[("RegexExtractor.match_number", "-1")])],
            ),
            reads("R", "ids_2"),
            reads("S", "ids_matchNr"),
            reads("T", "ids_x"),
        ],
        &["A -> R ids_2", "A -> S ids_matchNr"],
        &["T ids_x"],
    );
}

#[test]
fn later_in_the_script() {
    check(
        "only a loop inside the thread group brings it back",
        &[reads("Early", "x"), sets("A", "x")],
        &[],
        &["Early x"],
    );
    for class in [
        "LoopController",
        "WhileController",
        "ForeachController",
        "RunTime",
    ] {
        let script = script(&[group(
            "G",
            &[
                sets("Before", "x"),
                within(class, &[reads("R", "x"), sets("A", "x")]),
            ],
        )]);
        assert_eq!(needs(&script), ["A -> R x", "Before -> R x"], "{class}");
    }
    check(
        "not when the loop sets it before each time",
        &[within(
            "LoopController",
            &[sets("First", "x"), reads("R", "x"), sets("Last", "x")],
        )],
        &["First -> R x"],
        &[],
    );
    check(
        "the outer loop too, and never the request itself",
        &[within(
            "LoopController",
            &[
                within("LoopController", &[get("R", "/${x}", &[regex("x", &[])])]),
                sets("A", "x"),
            ],
        )],
        &["A -> R x"],
        &[],
    );
}

#[test]
fn values_that_are_passed_on() {
    let header = "vars.put('header', 'Bearer ' + vars.get('token'))";
    check(
        "by a script after the login, one before the reader, and one of its own",
        &[
            get(
                "Login",
                "/",
                &[regex("token", &[]), code("JSR223PostProcessor", header)],
            ),
            reads("R", "header"),
            code("JSR223Sampler", "vars.put('other', vars.get('header'))"),
            reads("S", "other"),
            get(
                "T",
                "/${mine}",
                &[code(
                    "JSR223PreProcessor",
                    "vars.put('mine', vars.get('token'))",
                )],
            ),
        ],
        &[
            "~Login -> R header",
            "~Login -> S other",
            "~Login -> Script header",
            "~Login -> T mine",
            "~Login -> T token",
            "~Script -> S other",
        ],
        &[],
    );
    let each = element(
        "ForeachController",
        "Each",
        &(text("ForeachController.inputVal", "ids") + &text("ForeachController.returnVal", "id")),
        &[reads("In", "id")],
    );
    check(
        "by a ForEach",
        &[
            get(
                "List",
                "/",
                &[regex("ids", &[("RegexExtractor.match_number", "-1")])],
            ),
            each,
            reads("After", "id"),
        ],
        &["List -> After id", "List -> In id"],
        &[],
    );
    check(
        "scripts that pass each other's values on don't go round forever",
        &[within(
            "LoopController",
            &[
                code("JSR223Sampler", "vars.put('a', vars.get('b'))"),
                code("JSR223Sampler", "vars.put('b', vars.get('a'))"),
            ],
        )],
        &["~Script -> Script a", "~Script -> Script b"],
        &[],
    );
}

#[test]
fn values_without_a_request() {
    let csv = |names| element("CSVDataSet", "CSV", &text("variableNames", names), &[]);
    let script = script(&[
        csv("user"),
        group(
            "G",
            &[
                csv("item"),
                sets("A", "token"),
                reads("G user", "user"),
                reads("G item", "item"),
            ],
        ),
        group("H", &[reads("H item", "item"), reads("H token", "token")]),
    ]);
    assert_eq!(needs(&script), [""; 0]);
    // Threads share nothing, so what another group sets doesn't help.
    assert_eq!(without_source(&script), ["H item item", "H token token"]);
    check(
        "a name in code can be the script's own",
        &[code("JSR223Sampler", "log.info(\"${name}\")")],
        &[],
        &[],
    );
}

#[test]
fn the_script_that_jmeter_ran() {
    let script = Script::new(&read(samples::DEPENDENCIES_SCRIPT), &[]).expect("followed");
    let mut expected: Vec<String> = samples::DEPENDENCIES
        .iter()
        .map(|one| {
            let guess = if one.guessed { "~" } else { "" };
            format!("{guess}{} -> {} {}", one.from, one.to, one.variable)
        })
        .collect();
    expected.sort();
    assert_eq!(needs(&script), expected);
    let missing: Vec<String> = samples::WITHOUT_SOURCE
        .iter()
        .map(|(reader, variable)| format!("{reader} {variable}"))
        .collect();
    assert_eq!(without_source(&script), missing);
}

fn cascade(twist: Twist) -> Script {
    let (script, ..) = twisted(Scenario::LoginCascade, 1, twist).expect("generates");
    Script::new(&read(&script), &[]).expect("followed")
}

/// Written by hand. The two action names are cut where the rest says nothing.
const TOKEN: [&str; 5] = [
    "GET /api/me",
    "GET /api/orders?status=open&page=1",
    "GET /api/items",
    "POST /api/cart/items",
    "POST /api/orders/${orderId}/confirm",
];
const ACTIONS: [&str; 2] = ["T03_My account", "T04_Checkout"];

#[test]
fn the_login_cascade() {
    let script = cascade(Twist::default());
    let mut expected: Vec<String> = TOKEN
        .iter()
        .map(|reader| format!("POST /api/session -> {reader} token"))
        .collect();
    expected.push("POST /api/cart/items -> POST /api/orders/${orderId}/confirm orderId".to_owned());
    expected.push("~Set cart reference -> POST /api/cart/items cartRef".to_owned());
    expected.sort();
    assert_eq!(needs(&script), expected);
    assert!(without_source(&script).is_empty());

    for (twist, effect) in [
        (Twist::default(), Effect::Fails),
        (
            Twist {
                next_loop: true,
                ..Twist::default()
            },
            Effect::NeverRuns,
        ),
    ] {
        let script = cascade(twist);
        let login = script
            .elements
            .iter()
            .find(|one| one.name == "POST /api/session");
        let login = login.expect("a login").id;
        let affected = Dependencies::new(&script).affected_by(&script, login);
        assert!(affected.iter().all(|one| one.effect == effect));
        let name = |id: ElementId| {
            let one = script
                .elements
                .iter()
                .find(|one| one.id == id)
                .expect("an element");
            one.name.clone()
        };
        let found: Vec<String> = affected.iter().map(|one| name(one.element)).collect();
        let [me, orders, items, cart, confirm] = TOKEN;
        let [account, checkout] = ACTIONS;
        let expected = [account, me, orders, checkout, items, cart, confirm];
        assert_eq!(found.len(), expected.len());
        for (found, expected) in found.iter().zip(expected) {
            assert!(found.starts_with(expected), "{found}");
        }
    }
}

#[test]
fn what_a_request_drags_along() {
    let script = script(&[group(
        "G",
        &[
            transaction(
                "Both",
                &[sets("A", "x"), get("B", "/${x}", &[regex("y", &[])])],
            ),
            transaction("Outer", &[transaction("Inner", &[reads("C", "y")])]),
            reads("D", "z"),
        ],
    )]);
    let paths = paths(&script);
    let id = |name: &str| {
        *paths
            .iter()
            .find(|(_, path)| last_name(path) == name)
            .expect("it")
            .0
    };
    let affected = |name: &str| -> Vec<String> {
        let all = Dependencies::new(&script).affected_by(&script, id(name));
        all.iter()
            .map(|one| last_name(&paths[&one.element]))
            .collect()
    };
    assert_eq!(affected("A"), ["B", "Outer", "Inner", "C"]);
    assert_eq!(affected("B"), ["Outer", "Inner", "C"]);
    assert!(affected("C").is_empty());
}

#[test]
fn ids_are_the_same_each_time_and_all_different() {
    let ids = || -> Vec<_> {
        let script = Script::new(&read(samples::DEPENDENCIES_SCRIPT), &[]).expect("followed");
        Dependencies::new(&script)
            .list
            .iter()
            .map(|one| one.id)
            .collect()
    };
    assert_eq!(ids(), ids());
    let all = ids();
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
}

#[test]
fn too_many_are_counted_and_left_out() {
    // Each of 400 requests may set the value that each of 400 others reads.
    let mut children: Vec<String> = (0..400).map(|at| keeps(&format!("A{at}"), "x")).collect();
    children.extend((0..400).map(|at| reads(&format!("R{at}"), "x")));
    let script = script(&[group("G", &children)]);
    let start = std::time::Instant::now();
    let found = Dependencies::new(&script);
    assert!(start.elapsed().as_secs() < 10);
    assert_eq!(found.list.len(), 100_000);
    assert_eq!(found.left_out, 150);
    let readers: BTreeSet<_> = found.list.iter().map(|one| one.to.0).collect();
    assert_eq!(readers.len(), 250);
}

#[test]
fn long_chains_of_scripts_stop_too() {
    // Each script passes the value of the one before it on.
    let pass = code("JSR223Sampler", "vars.put('x', vars.get('x'))");
    let mut children = vec![sets("A", "x")];
    children.extend(vec![pass; 700]);
    let script = script(&[group("G", &children)]);
    let start = std::time::Instant::now();
    let found = Dependencies::new(&script);
    assert!(start.elapsed().as_secs() < 10);
    assert!(found.left_out > 0 && found.list.len() < 100_000);
}

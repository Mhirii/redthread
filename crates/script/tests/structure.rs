//! What a script runs, its load and its checks. Expected values are written by hand.

mod common;

use std::time::Duration;

use common::*;
use redthread_core::{
    Check, CheckedResults, Comparison, ElementKind, Expected, GroupLoad, LoadShape, Loops, OnError,
    Order, QueryLanguage, ResponsePart, Setting, Stage,
};
use redthread_script::{Error, ProblemKind, Script};
use redthread_testgen::{Scenario, generate, samples};

fn enabled(script: &Script) -> Vec<String> {
    let paths = paths(script);
    let enabled = script.elements.iter().filter(|one| one.enabled);
    enabled.map(|one| paths[&one.id].clone()).collect()
}

fn problems(script: &Script) -> Vec<(String, ProblemKind)> {
    let paths = paths(script);
    let all = script.problems.iter();
    all.map(|one| (paths[&one.element].clone(), one.kind))
        .collect()
}

fn setting<T>(value: T, written: &str) -> Setting<T> {
    Setting {
        value: Some(value),
        written: written.to_owned(),
    }
}

fn seconds(value: u64, written: &str) -> Setting<Duration> {
    setting(Duration::from_secs(value), written)
}

#[test]
fn modules_run_what_is_switched_off() {
    let script = script(&[
        element(
            "!TestFragmentController",
            "Parts",
            "",
            &[transaction(
                "Log in",
                &[
                    request("login"),
                    element("!HTTPSamplerProxy", "old", "", &[]),
                ],
            )],
        ),
        group(
            "Buyers",
            &[
                module("m1", &["Plan", "Parts", "Log in"]),
                module("m2", &["Plan", "Parts"]),
                element(
                    "!GenericController",
                    "Off",
                    "",
                    &[module("m3", &["Plan", "Parts"])],
                ),
                // Its target is only there under another module's name.
                module("m4", &["Plan", "Buyers", "m1", "Log in"]),
            ],
        ),
    ]);
    assert_eq!(
        enabled(&script),
        [
            "Buyers",
            "Buyers > m1",
            "Buyers > m1 > Log in",
            "Buyers > m1 > Log in > login",
            "Buyers > m2",
            "Buyers > m2 > Parts",
            "Buyers > m2 > Parts > Log in",
            "Buyers > m2 > Parts > Log in > login",
            "Buyers > m4",
        ]
    );
    assert_eq!(
        problems(&script),
        [("Buyers > m4".to_owned(), ProblemKind::MissingModule)]
    );
    // Two places, so two IDs for the same request.
    let logins: Vec<_> = script
        .elements
        .iter()
        .filter(|one| one.name == "login" && one.enabled)
        .collect();
    assert_ne!(logins[0].id, logins[1].id);
}

#[test]
fn a_module_takes_the_last_element_with_its_path() {
    let script = script(&[group(
        "Buyers",
        &[
            element("!GenericController", "Part", "", &[request("first")]),
            element("!GenericController", "Part", "", &[request("last")]),
            module("m", &["Plan", "Buyers", "Part"]),
        ],
    )]);
    assert_eq!(
        enabled(&script),
        [
            "Buyers",
            "Buyers > m",
            "Buyers > m > Part",
            "Buyers > m > Part > last"
        ]
    );
}

#[test]
fn includes() {
    let fragment = |children: &[String]| element("!TestFragmentController", "F", "", children);
    let plan = jmx(&[group(
        "Buyers",
        &[
            include("i1", "C:\\scripts\\login.jmx"),
            include("i2", "/opt/none.jmx"),
            include("i3", "empty.jmx"),
        ],
    )]);
    let files = [
        (
            "login.jmx".to_owned(),
            jmx(&[fragment(&[request("login")]), fragment(&[request("no")])]),
        ),
        ("empty.jmx".to_owned(), jmx(&[group("G", &[request("no")])])),
    ];
    let script = Script::new(&plan, &files).unwrap();
    assert_eq!(
        enabled(&script),
        [
            "Buyers",
            "Buyers > i1",
            "Buyers > i1 > login",
            "Buyers > i2",
            "Buyers > i3"
        ]
    );
    assert_eq!(
        problems(&script),
        [
            ("Buyers > i2".to_owned(), ProblemKind::MissingFile),
            ("Buyers > i3".to_owned(), ProblemKind::NoFragment),
        ]
    );
    let files: Vec<_> = script
        .problems
        .iter()
        .map(|one| one.file.as_deref())
        .collect();
    assert_eq!(files, [Some("none.jmx"), Some("empty.jmx")]);
}

#[test]
fn a_script_that_runs_itself_is_refused() {
    let plan = jmx(&[group(
        "Buyers",
        &[controller(
            "Part",
            &[module("m", &["Plan", "Buyers", "Part"])],
        )],
    )]);
    assert!(matches!(
        Script::new(&plan, &[]),
        Err(Error::RunsItself { .. })
    ));

    let fragment = element(
        "!TestFragmentController",
        "F",
        "",
        &[include("again", "a.jmx")],
    );
    let files = [("a.jmx".to_owned(), jmx(&[fragment]))];
    let plan = jmx(&[group("Buyers", &[include("i", "a.jmx")])]);
    assert!(matches!(
        Script::new(&plan, &files),
        Err(Error::RunsItself { .. })
    ));
}

/// Thirty parts that each run the next one twice make a billion requests.
#[test]
fn a_script_that_multiplies_is_refused() {
    let mut parts = vec![element("!GenericController", "P0", "", &[request("r")])];
    for number in 1..30 {
        let before = format!("P{}", number - 1);
        let twice = [
            module("a", &["Plan", "G", &before]),
            module("b", &["Plan", "G", &before]),
        ];
        parts.push(element(
            "!GenericController",
            &format!("P{number}"),
            "",
            &twice,
        ));
    }
    parts.push(module("start", &["Plan", "G", "P29"]));
    let plan = jmx(&[group("G", &parts)]);
    assert!(matches!(Script::new(&plan, &[]), Err(Error::TooLarge)));
}

#[test]
fn modules_nested_too_deep_are_refused() {
    let part = |number: usize| {
        let next = module("m", &["Plan", "G", &format!("P{}", number + 1)]);
        element("!GenericController", &format!("P{number}"), "", &[next])
    };
    let run = |parts: usize| {
        let start = module("start", &["Plan", "G", "P0"]);
        let end = element(
            "!GenericController",
            &format!("P{parts}"),
            "",
            &[request("r")],
        );
        let parts: Vec<String> = (0..parts).map(part).chain([end, start]).collect();
        Script::new(&jmx(&[group("G", &parts)]), &[])
    };
    assert!(run(50).is_ok());
    assert!(matches!(run(150), Err(Error::TooDeep { .. })));
}

#[test]
fn a_module_in_an_included_file_is_not_followed() {
    let plan = jmx(&[group(
        "Buyers",
        &[controller("Part", &[request("a")]), include("i", "b.jmx")],
    )]);
    let fragment = element(
        "TestFragmentController",
        "F",
        "",
        &[module("m", &["Plan", "Buyers", "Part"])],
    );
    let script = Script::new(&plan, &[("b.jmx".to_owned(), jmx(&[fragment]))]).unwrap();
    assert_eq!(
        problems(&script),
        [("Buyers > i > m".to_owned(), ProblemKind::MissingModule)]
    );
    let requests = (script.elements.iter()).filter(|one| one.kind == ElementKind::Sampler);
    assert_eq!(requests.count(), 1);
}

#[test]
fn what_modules_repeat_has_a_limit_too() {
    let many = |parts: &[String]| {
        let modules = vec![module("m", &["Plan", "G", "Part"]); 500];
        let plan = jmx(&[group(
            "G",
            &[vec![controller("Part", parts)], modules].concat(),
        )]);
        Script::new(&plan, &[])
    };
    assert!(many(&[request("a")]).is_ok());
    // Nothing of these is kept, so counting what is kept isn't enough.
    let properties = "<intProp name=\"a\">1</intProp>".repeat(50_000);
    let timer = element("ConstantTimer", "t", &properties, &[]);
    assert_eq!(many(&[timer]), Err(Error::TooLarge));
    // Few elements with long texts.
    let long = "x".repeat(500_000);
    assert_eq!(many(&[request(&long)]), Err(Error::TooLarge));
    let texts = format!(
        "<collectionProp name=\"Asserion.test_strings\"><stringProp name=\"1\">{long}</stringProp></collectionProp>"
    );
    let check = element("ResponseAssertion", "check", &texts, &[]);
    assert_eq!(many(&[check]), Err(Error::TooLarge));
}

#[test]
fn the_same_file_gives_the_same_ids() {
    let ids = |script: &Script| script.elements.iter().map(|one| one.id).collect::<Vec<_>>();
    let plan = |name: &str| script(&[group("G", &[request("a"), request(name)])]);
    assert_eq!(ids(&plan("b")), ids(&plan("b")));
    assert!(
        ids(&plan("b"))
            .iter()
            .all(|id| !ids(&plan("c")).contains(id))
    );
    let mut all = ids(&plan("a"));
    all.dedup();
    assert_eq!(all.len(), 3);
}

#[test]
fn the_load_of_the_sample() {
    let (name, included) = samples::INCLUDED;
    let script = Script::new(&read(samples::SCRIPT), &[(name.to_owned(), read(included))]).unwrap();
    assert_eq!(script.problems, []);
    let paths = paths(&script);
    let load: Vec<(&str, &GroupLoad)> = script
        .load
        .iter()
        .map(|one| (paths[&one.element].as_str(), one))
        .collect();
    let once = LoadShape {
        threads: setting(1, "1"),
        ramp_up: seconds(1, "1"),
        loops: setting(Loops::Times(1), "1"),
        delay: None,
        duration: None,
    };
    assert_eq!(load.len(), 3);
    assert_eq!(
        (load[0].0, load[0].1.stage),
        ("setUp - Warm up", Stage::SetUp)
    );
    assert_eq!(load[0].1.shape.as_ref(), Some(&once));
    assert_eq!(
        (load[1].0, load[1].1.stage),
        ("TG_01 - Buyers", Stage::Main)
    );
    assert_eq!(load[1].1.on_error, OnError::StartNextLoop);
    assert_eq!(
        load[1].1.shape,
        Some(LoadShape {
            threads: setting(2, "${__P(threads,${buyers})}"),
            ramp_up: seconds(1, "${__P(ramp,1)}"),
            loops: setting(Loops::Times(2), "2"),
            delay: None,
            duration: None,
        })
    );
    assert_eq!(
        (load[2].0, load[2].1.stage),
        ("tearDown - Clean up", Stage::TearDown)
    );
    assert_eq!(load[2].1.on_error, OnError::Continue);
}

#[test]
fn load_written_in_other_ways() {
    let property = |name: &str, value: &str| {
        format!("<stringProp name=\"ThreadGroup.{name}\">{value}</stringProp>")
    };
    let scheduled = [
        property("num_threads", "${__Random(1,9)}"),
        property("ramp_time", ""),
        property("scheduler", "true"),
        property("duration", "600"),
        property("delay", ""),
        "<elementProp name=\"ThreadGroup.main_controller\" elementType=\"LoopController\" testname=\"Loop\"><intProp name=\"LoopController.loops\">-1</intProp></elementProp>".to_owned(),
    ]
    .concat();
    let script = script(&[
        element("ThreadGroup", "A", &scheduled, &[]),
        element(
            "kg.apc.jmeter.threads.UltimateThreadGroup",
            "B",
            "",
            &[request("r")],
        ),
        element("!ThreadGroup", "C", "", &[]),
    ]);
    assert_eq!(script.load.len(), 2);
    let shape = script.load[0].shape.as_ref().unwrap();
    assert_eq!(
        shape.threads,
        Setting {
            value: None,
            written: "${__Random(1,9)}".to_owned()
        }
    );
    assert_eq!(shape.ramp_up.value, None);
    assert_eq!(shape.loops, setting(Loops::Forever, "-1"));
    assert_eq!(
        (&shape.delay, &shape.duration),
        (&None, &Some(seconds(600, "600")))
    );
    // The shape of a plugin's group is its own.
    assert_eq!(script.load[1].shape, None);
}

#[test]
fn the_checks_of_the_sample() {
    let (name, included) = samples::INCLUDED;
    let script = Script::new(&read(samples::SCRIPT), &[(name.to_owned(), read(included))]).unwrap();
    let paths = paths(&script);
    let on = |name: &str| -> Vec<Option<&str>> {
        let named = script.assertions.iter().filter(|one| one.name == name);
        named
            .map(|one| one.on.map(|id| paths[&id].as_str()))
            .collect()
    };
    let check = |name: &str| {
        &script
            .assertions
            .iter()
            .find(|one| one.name == name)
            .unwrap()
            .check
    };
    assert_eq!(on("No error page"), [None]);
    assert_eq!(
        *check("No error page"),
        Check::Response {
            of: ResponsePart::Body,
            how: Comparison::Contains,
            negated: true,
            any: false,
            texts: vec!["Something went wrong".to_owned()],
        }
    );
    // In a switched off fragment that a module runs.
    let login = "TG_01 - Buyers > Log in (module) > T10_Log in";
    assert_eq!(on("Is JSON"), [Some(login)]);
    assert_eq!(
        *check("Is JSON"),
        Check::Query {
            language: QueryLanguage::JsonPath,
            of: ResponsePart::Body,
            query: "$.ok".to_owned(),
            expected: None,
            negated: false
        }
    );
    let post = format!("{login} > POST /login");
    assert_eq!(on("Logged in"), [Some(post.as_str())]);
    assert_eq!(
        *check("Logged in"),
        Check::Response {
            of: ResponsePart::Code,
            how: Comparison::Equals,
            negated: false,
            any: false,
            texts: vec!["200".to_owned()],
        }
    );
    assert_eq!(
        on("Fast enough"),
        [Some("TG_01 - Buyers > T30_Browse > Item ${id} details")]
    );
    assert_eq!(
        *check("Fast enough"),
        Check::Duration {
            at_most: setting(Duration::from_secs(2), "2000")
        }
    );
}

#[test]
fn checks_written_in_other_ways() {
    let checks = |class: &str, properties: &str| {
        let plan = [group(
            "G",
            &[element(
                "HTTPSamplerProxy",
                "r",
                "",
                &[element(class, "c", properties, &[])],
            )],
        )];
        script(&plan)
            .assertions
            .into_iter()
            .map(|one| one.check)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        checks(
            "SizeAssertion",
            "<stringProp name=\"SizeAssertion.size\">10</stringProp><intProp name=\"SizeAssertion.operator\">6</intProp>"
        ),
        [Check::Size {
            of: ResponsePart::Whole,
            bytes: setting(10, "10"),
            order: Order::AtMost
        }]
    );
    assert_eq!(
        checks(
            "JSONPathAssertion",
            "<stringProp name=\"JSON_PATH\">$.a</stringProp><stringProp name=\"EXPECTED_VALUE\">x</stringProp><boolProp name=\"JSONVALIDATION\">true</boolProp><boolProp name=\"INVERT\">true</boolProp>"
        ),
        [Check::Query {
            language: QueryLanguage::JsonPath,
            of: ResponsePart::Body,
            query: "$.a".to_owned(),
            // JMeter's default.
            expected: Some(Expected {
                how: Comparison::Matches,
                text: "x".to_owned()
            }),
            negated: true
        }]
    );
    assert_eq!(
        checks(
            "JMESPathAssertion",
            "<stringProp name=\"JMES_PATH\">a[0].b</stringProp><stringProp name=\"EXPECTED_VALUE\">x</stringProp><boolProp name=\"JSONVALIDATION\">true</boolProp><boolProp name=\"ISREGEX\">false</boolProp>"
        ),
        [Check::Query {
            language: QueryLanguage::JmesPath,
            of: ResponsePart::Body,
            query: "a[0].b".to_owned(),
            expected: Some(Expected {
                how: Comparison::Equals,
                text: "x".to_owned()
            }),
            negated: false
        }]
    );
    assert_eq!(
        checks(
            "XPath2Assertion",
            "<stringProp name=\"XPath.xpath\">//a</stringProp><stringProp name=\"Assertion.scope\">variable</stringProp><stringProp name=\"Scope.variable\">page</stringProp>"
        ),
        [Check::Query {
            language: QueryLanguage::XPath,
            of: ResponsePart::Variable("page".to_owned()),
            query: "//a".to_owned(),
            expected: None,
            negated: false
        }]
    );
    assert_eq!(checks("JSR223Assertion", ""), [Check::Script]);
    assert_eq!(
        checks("HTMLAssertion", ""),
        [Check::Other("HTMLAssertion".to_owned())]
    );
    assert_eq!(checks("!JSR223Assertion", ""), []);
    assert_eq!(checks("RegexExtractor", ""), []);
}

#[test]
fn what_a_size_check_measures() {
    let of = |properties: &str| {
        let check = element("SizeAssertion", "c", properties, &[]);
        let script = script(&[group(
            "G",
            &[element("HTTPSamplerProxy", "r", "", &[check])],
        )]);
        match &script.assertions[0].check {
            Check::Size { of, .. } => of.clone(),
            other => panic!("{other:?}"),
        }
    };
    let field = |name: &str| {
        of(&format!(
            "<stringProp name=\"Assertion.test_field\">SizeAssertion.{name}</stringProp>"
        ))
    };
    assert_eq!(field("response_network_size"), ResponsePart::Whole);
    assert_eq!(field("response_data"), ResponsePart::Body);
    assert_eq!(field("response_headers"), ResponsePart::Headers);
    assert_eq!(field("response_code"), ResponsePart::Code);
    assert_eq!(field("response_message"), ResponsePart::Message);
    assert_eq!(
        of(
            "<stringProp name=\"Assertion.scope\">variable</stringProp><stringProp name=\"Scope.variable\">n</stringProp>"
        ),
        ResponsePart::Variable("n".to_owned())
    );
}

/// The numbers are JMeter's, and so is what it does with ones that its window never writes.
#[test]
fn how_a_response_check_compares() {
    let how = |kind: u32| {
        let kind = format!("<intProp name=\"Assertion.test_type\">{kind}</intProp>");
        let check = element("ResponseAssertion", "c", &kind, &[]);
        let script = script(&[group(
            "G",
            &[element("HTTPSamplerProxy", "r", "", &[check])],
        )]);
        match script.assertions[0].check {
            Check::Response {
                how, negated, any, ..
            } => (how, negated, any),
            ref other => panic!("{other:?}"),
        }
    };
    assert_eq!(how(1), (Comparison::Matches, false, false));
    assert_eq!(how(2), (Comparison::Contains, false, false));
    assert_eq!(how(8 + 4), (Comparison::Equals, true, false));
    assert_eq!(how(16 + 32), (Comparison::Substring, false, true));
    assert_eq!(how(0), (Comparison::Matches, false, false));
    assert_eq!(how(2 + 8), (Comparison::Contains, false, false));
}

#[test]
fn which_results_a_check_reads() {
    let results = |scope: &str| {
        let scope = format!("<stringProp name=\"Assertion.scope\">{scope}</stringProp>");
        let check = element("DurationAssertion", "c", &scope, &[]);
        script(&[group("G", &[check])]).assertions[0].results
    };
    assert_eq!(results(""), CheckedResults::Own);
    assert_eq!(results("children"), CheckedResults::Nested);
    assert_eq!(results("all"), CheckedResults::Both);
}

#[test]
fn variables_come_from_everything_that_jmeter_reads() {
    let variables = |class: &str, list: &[(&str, &str)]| {
        let list: String = list
            .iter()
            .map(|(name, value)| format!("<elementProp name=\"{name}\" elementType=\"Argument\"><stringProp name=\"Argument.name\">{name}</stringProp><stringProp name=\"Argument.value\">{value}</stringProp></elementProp>"))
            .collect();
        element(
            class,
            "v",
            &format!("<collectionProp name=\"Arguments.arguments\">{list}</collectionProp>"),
            &[],
        )
    };
    let threads = |name: &str| {
        let threads =
            format!("<stringProp name=\"ThreadGroup.num_threads\">${{{name}}}</stringProp>");
        element("ThreadGroup", name, &threads, &[])
    };
    let part = |class: &str, name: &str, value: &str| {
        element(class, name, "", &[variables("Arguments", &[(name, value)])])
    };
    let plan = jmx(&[
        variables(
            "Arguments",
            &[("twice", "1"), ("twice", "2"), ("later", "1")],
        ),
        threads("twice"),
        threads("later"),
        threads("off"),
        threads("fragment"),
        threads("called"),
        threads("included"),
        threads("outside"),
        variables("Arguments", &[("later", "3")]),
        variables("!Arguments", &[("off", "4")]),
        part("TestFragmentController", "fragment", "5"),
        part("!GenericController", "called", "6"),
        group(
            "G",
            &[module("m", &["Plan", "called"]), include("i", "Vars.JMX")],
        ),
    ]);
    let files = [(
        "vars.jmx".to_owned(),
        jmx(&[
            variables("Arguments", &[("outside", "7")]),
            element(
                "!TestFragmentController",
                "F",
                "",
                &[variables("Arguments", &[("included", "8")])],
            ),
        ]),
    )];
    let script = Script::new(&plan, &files).unwrap();
    assert_eq!(script.problems, []);
    let values: Vec<Option<u32>> = script.load[..7]
        .iter()
        .map(|one| one.shape.as_ref().and_then(|shape| shape.threads.value))
        .collect();
    assert_eq!(
        values,
        [Some(1), Some(3), None, Some(5), Some(6), Some(8), None]
    );
}

#[test]
fn a_module_runs_its_target_in_place_of_what_it_holds() {
    let with_child = |module: String| {
        let (start, _) = module.split_once("<hashTree></hashTree>").unwrap();
        format!("{start}<hashTree>{}</hashTree>", request("held"))
    };
    let script = script(&[group(
        "G",
        &[
            controller("Part", &[request("a")]),
            with_child(module("m", &["Plan", "G", "Part"])),
        ],
    )]);
    assert_eq!(
        enabled(&script),
        [
            "G",
            "G > Part",
            "G > Part > a",
            "G > m",
            "G > m > Part",
            "G > m > Part > a"
        ]
    );
}

/// The script of both scenarios. The numbers are those of `script.rs` in `testgen`.
#[test]
fn the_generated_script() {
    let script = Script::new(&read(&generate(Scenario::CleanRun, 1).unwrap().script), &[]).unwrap();
    assert_eq!(script.problems, []);
    let group = |id, threads, written: &str, ramp_up, ramp_written: &str| GroupLoad {
        element: id,
        stage: Stage::Main,
        on_error: OnError::Continue,
        shape: Some(LoadShape {
            threads: setting(threads, written),
            ramp_up: seconds(ramp_up, ramp_written),
            loops: setting(Loops::Forever, "-1"),
            delay: None,
            duration: Some(seconds(1200, "1200")),
        }),
    };
    let groups: Vec<_> = script
        .elements
        .iter()
        .filter(|one| one.kind == ElementKind::ThreadGroup)
        .collect();
    assert_eq!(groups[0].name, "TG_01 - Shoppers");
    assert_eq!(groups[1].name, "TG_02 - Stock feed");
    assert_eq!(
        script.load,
        [
            group(groups[0].id, 30, "30", 120, "120"),
            group(groups[1].id, 5, "5", 20, "20"),
        ]
    );
    let actions: Vec<(&str, ElementKind)> = script
        .elements
        .iter()
        .filter(|one| one.is_user_action)
        .map(|one| (one.name.split('_').next().unwrap(), one.kind))
        .collect();
    let normal = ElementKind::Transaction {
        parent_sample: false,
    };
    let parent = ElementKind::Transaction {
        parent_sample: true,
    };
    assert_eq!(
        actions,
        [
            ("T01", normal),
            ("T02", normal),
            ("T03", parent),
            ("T04", normal)
        ]
    );
    let off: Vec<&str> = script
        .elements
        .iter()
        .filter(|one| !one.enabled)
        .map(|one| one.name.as_str())
        .collect();
    assert_eq!(off, ["POST /login (old, do not use)"]);
    assert_eq!(script.assertions, []);
}

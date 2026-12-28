//! Reads the generated files as an outsider would: the JMX as XML, the JTL and the metrics
//! as CSV. Nothing here looks inside the generator.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jiff::{SignedDuration, Timestamp};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use redthread_testgen::expected::{
    ElementKind, Expected, Failure, Incident, IncidentKind, Metric, PhaseKind, Window,
};
use redthread_testgen::{Dataset, Scenario, generate};
use sha2::{Digest, Sha256};

const SEEDS: [u64; 3] = [1, 7, 4242];
const SCENARIOS: [Scenario; 7] = [
    Scenario::CleanRun,
    Scenario::LoginCascade,
    Scenario::ErrorBurst,
    Scenario::GeneralOutage,
    Scenario::Regression,
    Scenario::LoadOnly,
    Scenario::PoolSaturation,
];

fn dataset(scenario: Scenario, seed: u64) -> Dataset {
    generate(scenario, seed).expect("generates")
}

// The JMX.

#[derive(Default)]
struct Node {
    tag: String,
    attributes: BTreeMap<String, String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn attribute(&self, name: &str) -> &str {
        self.attributes.get(name).map_or("", String::as_str)
    }

    fn all<'a>(&'a self, found: &mut Vec<&'a Node>) {
        found.push(self);
        for child in &self.children {
            child.all(found);
        }
    }

    /// The text of the first property with this name, at any depth.
    fn prop(&self, name: &str) -> Option<&str> {
        let mut found = Vec::new();
        self.all(&mut found);
        found
            .into_iter()
            .find(|node| node.attribute("name") == name)
            .map(|node| node.text.as_str())
    }
}

fn node(start: &BytesStart) -> Node {
    let attributes = start
        .attributes()
        .map(|attribute| {
            let attribute = attribute.expect("attribute");
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .expect("attribute value");
            (attribute.key.as_ref().to_owned(), value.into_owned())
        })
        .collect();
    Node {
        tag: start.name().as_ref().to_owned(),
        attributes,
        ..Node::default()
    }
}

fn parse_xml(bytes: &[u8]) -> Node {
    let text = std::str::from_utf8(bytes).expect("UTF-8");
    let mut reader = Reader::from_str(text);
    let mut open = vec![Node::default()];
    loop {
        match reader.read_event().expect("well-formed XML") {
            Event::Start(start) => open.push(node(&start)),
            Event::Empty(start) => {
                let child = node(&start);
                open.last_mut().expect("parent").children.push(child);
            }
            Event::End(_) => {
                let mut done = open.pop().expect("open element");
                // Indentation around child elements isn't content.
                if !done.children.is_empty() {
                    done.text.clear();
                }
                open.last_mut().expect("parent").children.push(done);
            }
            Event::Text(part) => {
                let part = part.xml10_content();
                open.last_mut().expect("parent").text.push_str(&part);
            }
            Event::GeneralRef(reference) => {
                let character = reference
                    .resolve_char_ref()
                    .expect("character reference")
                    .map(String::from)
                    .or_else(|| {
                        quick_xml::escape::resolve_xml_entity(&reference).map(str::to_owned)
                    })
                    .expect("known entity");
                open.last_mut().expect("parent").text.push_str(&character);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut root = open.pop().expect("root");
    root.children.pop().expect("jmeterTestPlan")
}

/// The elements of a `hashTree`, each with the `hashTree` that follows it.
fn pairs(tree: &Node) -> Vec<(&Node, &Node)> {
    assert_eq!(tree.tag, "hashTree");
    assert_eq!(tree.children.len() % 2, 0, "element without hashTree");
    tree.children
        .chunks(2)
        .map(|pair| {
            assert_ne!(pair[0].tag, "hashTree");
            assert_eq!(pair[1].tag, "hashTree");
            (&pair[0], &pair[1])
        })
        .collect()
}

#[derive(Debug, Clone)]
struct Request {
    element: String,
    label: String,
    reads_token: bool,
}

/// One row an iteration writes.
struct Slot {
    element: String,
    label: String,
    kind: ElementKind,
    reads_token: bool,
    /// Index of the controller's slot around this one.
    controller: Option<usize>,
    /// The controller's row comes before its requests instead of after them.
    parent_sample: bool,
}

/// The schedule of a thread group.
struct Load {
    threads: u32,
    delay: SignedDuration,
    ramp_up: SignedDuration,
    duration: SignedDuration,
}

struct Script {
    load: Vec<Load>,
    /// Thread group name to the rows one iteration writes, in order.
    groups: BTreeMap<String, Vec<Slot>>,
    disabled: Vec<String>,
    under_parent_sample: Vec<String>,
}

impl Script {
    /// How many users should be there `since` the start of the test, before it ends.
    fn users(&self, since: SignedDuration) -> u32 {
        let started = |load: &Load| {
            let start = |thread| load.delay + load.ramp_up * thread / load.threads as i32;
            let threads = (0..load.threads as i32).filter(|thread| start(*thread) <= since);
            threads.count() as u32
        };
        self.load.iter().map(started).sum()
    }

    fn elements(&self) -> BTreeSet<&str> {
        self.groups
            .values()
            .flatten()
            .map(|slot| slot.element.as_str())
            .collect()
    }
}

fn request(path: &str, element: &Node, tree: &Node) -> Request {
    let reads = |node: &Node| {
        let mut found = Vec::new();
        node.all(&mut found);
        found.iter().any(|node| node.text.contains("${token}"))
    };
    let label = element.attribute("testname").to_owned();
    Request {
        element: format!("{path} > {label}"),
        label,
        reads_token: reads(element) || reads(tree),
    }
}

fn enabled_samplers<'a>(tree: &'a Node, disabled: &mut Vec<String>) -> Vec<(&'a Node, &'a Node)> {
    pairs(tree)
        .into_iter()
        .filter(|(element, _)| {
            let enabled = element.attribute("enabled") == "true";
            if !enabled {
                disabled.push(element.attribute("testname").to_owned());
            }
            enabled
        })
        .collect()
}

fn script(jmx: &[u8]) -> Script {
    let root = parse_xml(jmx);
    assert_eq!(root.tag, "jmeterTestPlan");
    let (_, plan_tree) = pairs(&root.children[0])[0];
    let mut script = Script {
        load: Vec::new(),
        groups: BTreeMap::new(),
        disabled: Vec::new(),
        under_parent_sample: Vec::new(),
    };
    for (group, tree) in pairs(plan_tree) {
        if group.tag != "ThreadGroup" {
            continue;
        }
        let number = |name: &str| match group.prop(name).expect("a schedule") {
            "" => 0,
            text => text.parse().expect("a number"),
        };
        script.load.push(Load {
            threads: number("ThreadGroup.num_threads"),
            delay: SignedDuration::from_secs(number("ThreadGroup.delay").into()),
            ramp_up: SignedDuration::from_secs(number("ThreadGroup.ramp_time").into()),
            duration: SignedDuration::from_secs(number("ThreadGroup.duration").into()),
        });
        let name = group.attribute("testname").to_owned();
        let mut slots: Vec<Slot> = Vec::new();
        for (element, tree) in enabled_samplers(tree, &mut script.disabled) {
            let label = element.attribute("testname").to_owned();
            let path = format!("{name} > {label}");
            let slot = |request: Request, controller| Slot {
                element: request.element,
                label: request.label,
                kind: ElementKind::Request,
                reads_token: request.reads_token,
                controller,
                parent_sample: false,
            };
            if element.tag != "TransactionController" {
                slots.push(slot(request(&name, element, tree), None));
                continue;
            }
            let parent_sample = element.prop("TransactionController.parent") == Some("true");
            let children: Vec<Request> = enabled_samplers(tree, &mut script.disabled)
                .into_iter()
                .map(|(child, tree)| request(&path, child, tree))
                .collect();
            let reads_token = children.iter().any(|child| child.reads_token);
            let total = Slot {
                element: path,
                label,
                kind: ElementKind::TransactionController,
                reads_token: parent_sample && reads_token,
                controller: None,
                parent_sample,
            };
            if parent_sample {
                script
                    .under_parent_sample
                    .extend(children.iter().map(|child| child.label.clone()));
                let controller = slots.len();
                slots.push(total);
                slots.extend(children.into_iter().map(|one| slot(one, Some(controller))));
            } else {
                let controller = slots.len() + children.len();
                slots.extend(children.into_iter().map(|one| slot(one, Some(controller))));
                slots.push(total);
            }
        }
        script.groups.insert(name, slots);
    }
    script
}

/// Whether `label` fits `pattern`, where `${name}` stands for any text.
fn fits(pattern: &str, label: &str) -> bool {
    let Some((head, rest)) = pattern.split_once("${") else {
        return pattern == label;
    };
    let Some((_, tail)) = rest.split_once('}') else {
        return false;
    };
    let Some(label) = label.strip_prefix(head) else {
        return false;
    };
    (0..=label.len())
        .filter(|at| label.is_char_boundary(*at))
        .any(|at| fits(tail, &label[at..]))
}

// The JTL.

struct Row {
    start: Timestamp,
    elapsed: SignedDuration,
    idle: SignedDuration,
    label: String,
    code: String,
    message: String,
    thread: String,
    success: bool,
    group_threads: u32,
    all_threads: u32,
}

fn rows(jtl: &[u8]) -> Vec<Row> {
    let mut reader = csv::Reader::from_reader(jtl);
    let header = reader.headers().expect("header").clone();
    assert_eq!(
        header.iter().collect::<Vec<_>>().join(","),
        "timeStamp,elapsed,label,responseCode,responseMessage,threadName,dataType,success,\
         failureMessage,bytes,sentBytes,grpThreads,allThreads,URL,Latency,IdleTime,Connect"
    );
    reader
        .records()
        .map(|record| {
            let record = record.expect("record");
            let field = |name: &str| {
                let at = header.iter().position(|one| one == name).expect("column");
                record[at].to_owned()
            };
            let number = |name: &str| field(name).parse::<i64>().expect("number");
            Row {
                start: Timestamp::from_millisecond(number("timeStamp")).expect("time"),
                elapsed: SignedDuration::from_millis(number("elapsed")),
                idle: SignedDuration::from_millis(number("IdleTime")),
                label: field("label"),
                code: field("responseCode"),
                message: field("responseMessage"),
                thread: field("threadName"),
                success: field("success") == "true",
                group_threads: number("grpThreads") as u32,
                all_threads: number("allThreads") as u32,
            }
        })
        .collect()
}

/// A row placed in the script.
struct Placed<'a> {
    row: &'a Row,
    slot: &'a Slot,
    iteration: usize,
}

/// Follows each thread through its script, which gives every row its element and iteration.
/// Panics on a row the script can't have written at that point.
fn place<'a>(script: &'a Script, rows: &'a [Row]) -> BTreeMap<&'a str, Vec<Placed<'a>>> {
    let mut threads: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows {
        threads.entry(&row.thread).or_default().push(row);
    }
    threads
        .into_iter()
        .map(|(thread, rows)| {
            let slots = &script.groups[group(thread)];
            let mut placed = Vec::new();
            // Each row takes the next place, so the index counts through the iterations.
            for (position, row) in rows.iter().enumerate() {
                let mut at = position % slots.len();
                if !fits(&slots[at].label, &row.label) {
                    // A thread stopped inside a controller still writes the controller's row.
                    assert_eq!(
                        position + 1,
                        rows.len(),
                        "{thread}: unexpected {}",
                        row.label
                    );
                    at = slots[at].controller.expect("inside a controller");
                    assert!(
                        fits(&slots[at].label, &row.label),
                        "{thread}: {}",
                        row.label
                    );
                }
                placed.push(Placed {
                    row,
                    slot: &slots[at],
                    iteration: position / slots.len(),
                });
            }
            (thread, placed)
        })
        .collect()
}

fn group(thread: &str) -> &str {
    thread.rsplit_once(' ').expect("thread name").0
}

/// A controller's row against the rows of its requests. `last` allows for a thread that had to
/// stop inside the controller.
fn check_total(thread: &str, one: &Placed, children: &[&Row], last: bool) {
    let row = one.row;
    let finish = |row: &Row| row.start.checked_add(row.elapsed + row.idle).expect("time");
    let failing = children.iter().filter(|child| !child.success).count();
    assert_eq!(row.success, failing == 0, "{thread}: {}", row.label);
    let Some(end) = children.iter().map(|child| finish(child)).max() else {
        // JMeter writes this row even when the thread stops before the first request.
        assert!(last && one.slot.parent_sample, "{thread}: {}", row.label);
        assert_eq!((row.code.as_str(), row.message.as_str()), ("", ""));
        assert!(row.elapsed.is_zero());
        return;
    };
    assert!(children.iter().all(|child| row.start <= child.start));
    assert_eq!(finish(row), end);
    if one.slot.parent_sample && row.message.is_empty() {
        assert!(last, "{thread}: {}", row.label);
        assert!(row.idle.is_zero());
        return;
    }
    let sum = children
        .iter()
        .fold(SignedDuration::ZERO, |sum, child| sum + child.elapsed);
    assert_eq!(row.elapsed, sum);
    let first_failing = children.iter().find(|child| !child.success);
    let code = first_failing.map_or("200", |child| match one.slot.parent_sample {
        true => child.code.as_str(),
        false => "",
    });
    assert_eq!(row.code, code);
    let message = |samples: usize| {
        format!(
            "Number of samples in transaction : {samples}, number of failing samples : {failing}"
        )
    };
    // JMeter counts the request it was about to send when the thread had to stop.
    assert!(
        row.message == message(children.len())
            || last && !one.slot.parent_sample && row.message == message(children.len() + 1),
        "{thread}: {}",
        row.message
    );
}

fn median(mut values: Vec<SignedDuration>) -> SignedDuration {
    values.sort();
    values[values.len() / 2]
}

fn assert_level(
    element: &str,
    what: &str,
    one: SignedDuration,
    other: SignedDuration,
    percent: i32,
) {
    let allowed = one * percent / 100 + SignedDuration::from_millis(2);
    assert!(
        (one - other).abs() <= allowed,
        "{element}: {what}: {one:?} against {other:?}"
    );
}

fn expected(data: &Dataset) -> Expected {
    serde_json::from_str(data.expected).expect("expected.json")
}

// Tests.

#[test]
fn same_seed_same_bytes_and_another_seed_differs() {
    for scenario in SCENARIOS {
        let one = dataset(scenario, 1);
        assert_eq!(one, dataset(scenario, 1));
        let other = dataset(scenario, 2);
        assert_ne!(one.results, other.results);
        assert_ne!(one.metrics, other.metrics);
    }
}

#[test]
fn written_files_hold_the_dataset() {
    let data = dataset(Scenario::CleanRun, 1);
    let folder = std::env::temp_dir().join(format!("redthread-testgen-{}", std::process::id()));
    data.write_to(&folder).expect("writes");
    let read = |name: &str| std::fs::read(folder.join(name)).expect("reads");
    assert_eq!(read("script.jmx"), data.script);
    assert_eq!(read("results.jtl"), data.results);
    assert_eq!(read("metrics.csv"), data.metrics);
    assert_eq!(read("expected.json"), data.expected.as_bytes());
    assert_eq!(read("slas.yaml"), data.slas.as_bytes());
    std::fs::remove_dir_all(folder).expect("removes");
}

#[test]
fn script_is_messy_on_purpose() {
    let data = dataset(Scenario::CleanRun, 1);
    let root = parse_xml(&data.script);
    let mut nodes = Vec::new();
    root.all(&mut nodes);
    let tagged = |tag: &str| {
        nodes
            .iter()
            .filter(|node| node.tag == tag)
            .collect::<Vec<_>>()
    };
    let names: Vec<&str> = tagged("HTTPSamplerProxy")
        .iter()
        .map(|node| node.attribute("testname"))
        .collect();
    assert!(names.iter().any(|name| name.contains("${")));
    assert_eq!(
        names
            .iter()
            .filter(|name| **name == "GET /api/items")
            .count(),
        2
    );
    let modes: BTreeSet<_> = tagged("TransactionController")
        .iter()
        .map(|node| node.prop("TransactionController.parent"))
        .collect();
    assert_eq!(modes, BTreeSet::from([Some("false"), Some("true")]));
    assert!(tagged("TransactionController").iter().any(|node| {
        node.attribute("testname")
            .contains("do not use the old one")
            && node.attribute("testname").contains('&')
    }));
    let groovy = tagged("JSR223Sampler")[0];
    assert_eq!(groovy.prop("scriptLanguage"), Some("groovy"));
    let code = groovy.prop("script").expect("script");
    assert!(code.contains(r#"vars.put("cartRef", "#), "{code}");
    assert!(
        code.contains('&') && code.contains('\n'),
        "escaping: {code}"
    );
    let regex = tagged("RegexExtractor")[0].prop("RegexExtractor.regex");
    assert_eq!(regex, Some(r#""orderId"\s*:\s*"([^"]+)""#));
    let parsed = script(&data.script);
    assert_eq!(parsed.disabled, ["POST /login (old, do not use)"]);
    assert_eq!(parsed.under_parent_sample.len(), 2);
}

#[test]
fn every_label_comes_from_an_enabled_element() {
    for scenario in SCENARIOS {
        let data = dataset(scenario, 1);
        let script = script(&data.script);
        let labels: BTreeSet<&str> = script
            .groups
            .values()
            .flatten()
            .map(|slot| slot.label.as_str())
            .collect();
        let rows = rows(&data.results);
        for row in &rows {
            // The order id is substituted into the confirm request.
            assert!(
                labels.iter().any(|label| fits(label, &row.label)),
                "{}",
                row.label
            );
            assert!(!row.label.contains("${"), "{}", row.label);
            assert!(!script.disabled.contains(&row.label), "{}", row.label);
        }
        for label in labels {
            assert!(
                rows.iter().any(|row| fits(label, &row.label)),
                "{label} never ran"
            );
        }
    }
}

#[test]
fn threads_follow_the_script_in_order() {
    for scenario in SCENARIOS {
        for seed in SEEDS {
            let data = dataset(scenario, seed);
            let run = expected(&data).run;
            let script = script(&data.script);
            let rows = rows(&data.results);

            let finish = |row: &Row| row.start.checked_add(row.elapsed + row.idle).expect("time");

            let threads = place(&script, &rows);
            let started: u32 = script.load.iter().map(|load| load.threads).sum();
            assert_eq!(threads.len(), started as usize);
            for (thread, placed) in &threads {
                let mut free_at = run.start;
                for (at, one) in placed.iter().enumerate() {
                    let row = one.row;
                    assert!(run.start <= row.start && row.start < run.end, "{thread}");
                    if one.slot.kind == ElementKind::Request {
                        assert!(free_at <= row.start, "{thread}: overlap at {}", row.label);
                        assert!(row.idle.is_zero());
                        free_at = finish(row);
                        continue;
                    }
                    let inside = |other: &&Placed| {
                        other.iteration == one.iteration
                            && other.slot.controller.is_some_and(|controller| {
                                std::ptr::eq(
                                    &raw const script.groups[group(thread)][controller],
                                    one.slot,
                                )
                            })
                    };
                    let children: Vec<&Row> = if one.slot.parent_sample {
                        placed[at + 1..]
                            .iter()
                            .take_while(inside)
                            .map(|child| child.row)
                            .collect()
                    } else {
                        placed[..at]
                            .iter()
                            .rev()
                            .take_while(inside)
                            .map(|child| child.row)
                            .collect()
                    };
                    check_total(
                        thread,
                        one,
                        &children,
                        at + children.len() + 1 >= placed.len(),
                    );
                }
            }

            for row in &rows {
                assert!(row.group_threads >= 1 && row.group_threads <= row.all_threads);
            }
        }
    }
}

#[test]
fn clean_run_and_regression_have_no_failure_and_level_times() {
    let both = [Scenario::CleanRun, Scenario::Regression];
    for (scenario, seed) in both
        .into_iter()
        .flat_map(|one| SEEDS.map(|seed| (one, seed)))
    {
        let data = dataset(scenario, seed);
        let expected = expected(&data);
        assert!(expected.incidents.is_empty());
        let script = script(&data.script);
        let rows = rows(&data.results);
        // A controller whose thread stops before its first request has no code.
        assert!(rows.iter().all(|row| {
            row.success && (row.code == "200" || row.code.is_empty() && row.elapsed.is_zero())
        }));

        let half = expected
            .run
            .start
            .checked_add(expected.run.end.duration_since(expected.run.start) / 2)
            .expect("time");
        let mut elements: HashMap<&str, Vec<&Row>> = HashMap::new();
        for placed in place(&script, &rows).into_values().flatten() {
            elements
                .entry(&placed.slot.element)
                .or_default()
                .push(placed.row);
        }
        assert_eq!(elements.len(), script.elements().len());
        for (element, rows) in elements {
            let pick = |keep: &dyn Fn(&Row) -> bool| -> Vec<SignedDuration> {
                rows.iter()
                    .filter(|row| keep(row))
                    .map(|row| row.elapsed)
                    .collect()
            };
            let first = pick(&|row| row.start < half);
            let second = pick(&|row| row.start >= half);
            assert!(first.len() >= 100 && second.len() >= 100, "{element}");
            assert_level(element, "halves", median(first), median(second), 10);

            let light = pick(&|row| row.all_threads <= 28);
            let full = pick(&|row| row.all_threads == 35);
            assert!(light.len() >= 20, "{element}: {}", light.len());
            assert_level(element, "load", median(full), median(light), 25);
        }
    }
}

#[test]
fn script_results_and_metrics_have_the_same_users() {
    for scenario in SCENARIOS {
        let data = dataset(scenario, 1);
        let expected = expected(&data);
        let script = script(&data.script);
        let run = &expected.run;
        for load in &script.load {
            let stop = run.start.checked_add(load.delay + load.duration);
            assert_eq!(stop.expect("time"), run.end);
        }
        for row in rows(&data.results).iter().filter(|row| end(row) < run.end) {
            let users = script.users(end(row).duration_since(run.start));
            assert_eq!(row.all_threads, users, "{scenario:?} at {}", end(row));
        }

        let mut reader = csv::Reader::from_reader(data.metrics.as_slice());
        assert_eq!(
            reader.headers().expect("header").iter().collect::<Vec<_>>(),
            ["time", "app_cpu_percent", "app_heap_mb", "db_pool_active"]
        );
        let records: Vec<csv::StringRecord> = reader
            .records()
            .map(|record| record.expect("record"))
            .collect();
        assert_eq!(records.len(), 121);
        let pool_full_from = (scenario == Scenario::PoolSaturation).then(|| {
            let slow_from = expected.incidents[0].cause_window.start;
            let before = SignedDuration::from_secs(20);
            slow_from.checked_sub(before).expect("time")
        });
        let offset = expected.metrics_utc_offset.0;
        for (index, record) in records.iter().enumerate() {
            let local: jiff::civil::DateTime = record[0].parse().expect("local time");
            let at = offset.to_timestamp(local).expect("timestamp");
            let since = at.duration_since(run.start);
            assert_eq!(since, SignedDuration::from_secs(10) * index as i32);
            let users = script.users(since);
            let cpu: f64 = record[1].parse().expect("cpu");
            let heap: u32 = record[2].parse().expect("heap");
            let pool: u32 = record[3].parse().expect("pool");
            let least_cpu = 6.0 + 1.1 * f64::from(users);
            assert!(
                (least_cpu - 0.01..=least_cpu + 3.01).contains(&cpu),
                "{cpu}"
            );
            let least_heap = 420 + 6 * users;
            assert!((least_heap..=least_heap + 20).contains(&heap), "{heap}");
            if pool_full_from.is_some_and(|full| full <= at) {
                assert_eq!(pool, 20, "{at}");
            } else {
                let least_pool = 1 + users / 5;
                assert!((least_pool..=least_pool + 1).contains(&pool), "{pool}");
            }
        }
    }
}

#[test]
fn unauthorized_only_after_a_failed_login_in_the_same_iteration() {
    for seed in SEEDS {
        let data = dataset(Scenario::LoginCascade, seed);
        let script = script(&data.script);
        let rows = rows(&data.results);
        let mut refused = 0;
        for (thread, placed) in place(&script, &rows) {
            let mut failed_login = None;
            for one in placed {
                if one.slot.label == "POST /api/session" && !one.row.success {
                    failed_login = Some(one.iteration);
                }
                let after = failed_login == Some(one.iteration);
                let label = &one.row.label;
                if after && one.slot.reads_token {
                    assert_eq!(one.row.code, "401", "{thread}: {label}");
                    refused += 1;
                } else {
                    assert_ne!(one.row.code, "401", "{thread}: {label}");
                }
            }
        }
        assert!(refused > 100);
    }
}

#[test]
fn login_cascade_matches_the_expected_results() {
    for seed in SEEDS {
        let data = dataset(Scenario::LoginCascade, seed);
        let expected = expected(&data);
        let [incident] = expected.incidents.as_slice() else {
            panic!("exactly one incident");
        };
        let script = script(&data.script);
        let rows = rows(&data.results);
        assert_eq!(incident.kind, IncidentKind::Errors);
        let window = &incident.cause_window;
        let symptom = incident.symptom.as_ref().expect("one symptom");
        let consequences_end_by = incident.consequences_end_by.expect("an end");

        let listed: Vec<&Failure> = incident
            .consequences
            .iter()
            .chain(&incident.failed_containers)
            .collect();
        let failing: BTreeSet<&str> = listed
            .iter()
            .map(|one| one.element.as_str())
            .chain([symptom.element.as_str()])
            .collect();
        let healthy: BTreeSet<&str> = incident
            .must_stay_healthy
            .iter()
            .map(String::as_str)
            .collect();
        assert!(failing.is_disjoint(&healthy));
        let all: BTreeSet<&str> = failing.union(&healthy).copied().collect();
        assert_eq!(all, script.elements());

        let affected: BTreeSet<&str> = incident
            .affected_threads
            .iter()
            .map(String::as_str)
            .collect();
        let mut seen_failing = BTreeSet::new();
        let mut seen_threads = BTreeSet::new();
        for (thread, placed) in place(&script, &rows) {
            let mut recovered = false;
            for one in placed {
                let (row, element) = (one.row, one.slot.element.as_str());
                let is_symptom = element == symptom.element;
                if is_symptom {
                    assert_eq!(row.label, symptom.label);
                    let inside = window.start <= row.start && row.start < window.end;
                    let should_fail = inside && affected.contains(thread);
                    assert_eq!(!row.success, should_fail, "{thread} at {}", row.start);
                    recovered |= row.success && row.start >= window.end;
                }
                if row.success {
                    continue;
                }
                seen_failing.insert(element);
                seen_threads.insert(thread);
                let end = row.start.checked_add(row.elapsed + row.idle).expect("time");
                // A controller row starts with its first child, which may be before the window.
                let since = match one.slot.kind {
                    ElementKind::Request => row.start,
                    ElementKind::TransactionController => end,
                };
                assert!(since >= window.start, "{thread}: {}", row.label);
                assert!(end <= consequences_end_by, "{thread}: {}", row.label);
                if is_symptom {
                    assert_eq!(row.code, symptom.response_code);
                    continue;
                }
                let failure = listed
                    .iter()
                    .find(|one| one.element == element)
                    .unwrap_or_else(|| panic!("{element} isn't expected to fail"));
                assert!(fits(&failure.label_pattern, &row.label), "{}", row.label);
                assert_eq!(row.code, failure.response_code.as_deref().unwrap_or(""));
                assert_eq!(failure.kind, one.slot.kind, "{element}");
            }
            if affected.contains(thread) {
                assert!(recovered, "{thread} never logs in again");
            }
        }
        assert_eq!(seen_failing, failing);
        assert_eq!(seen_threads, affected);
    }
}

/// The first 16 digits of the SHA-256 of the script, the results and the metrics.
#[test]
fn older_scenarios_stay_byte_for_byte() {
    let script = "81d2405c2d9f9b56";
    let known = [
        (
            Scenario::CleanRun,
            1,
            "89a734923dbb4ea6",
            "ad76705c183538f3",
        ),
        (
            Scenario::CleanRun,
            7,
            "b36912e712a9f920",
            "1c9805e57017a8aa",
        ),
        (
            Scenario::CleanRun,
            4242,
            "ea6832421963abb2",
            "82a2955be9e9fd97",
        ),
        (
            Scenario::LoginCascade,
            1,
            "3914199576e636be",
            "ad76705c183538f3",
        ),
        (
            Scenario::LoginCascade,
            7,
            "af299dfdda0e6e41",
            "1c9805e57017a8aa",
        ),
        (
            Scenario::LoginCascade,
            4242,
            "ed84cf10b0a699ea",
            "82a2955be9e9fd97",
        ),
    ];
    let hash = |bytes: &[u8]| {
        let digits = Sha256::digest(bytes);
        digits[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    for (scenario, seed, results, metrics) in known {
        let data = dataset(scenario, seed);
        assert_eq!(hash(&data.script), script, "{scenario:?} {seed}");
        assert_eq!(hash(&data.results), results, "{scenario:?} {seed}");
        assert_eq!(hash(&data.metrics), metrics, "{scenario:?} {seed}");
    }
}

fn holds(window: &Window, at: Timestamp) -> bool {
    window.start <= at && at < window.end
}

fn end(row: &Row) -> Timestamp {
    row.start.checked_add(row.elapsed + row.idle).expect("time")
}

/// Every element is either said to be hit in some way, or to stay healthy.
fn assert_covers_the_script(incident: &Incident, script: &Script) {
    let touched: BTreeSet<&str> = [
        &incident.affected,
        &incident.consequences,
        &incident.failed_containers,
    ]
    .into_iter()
    .flatten()
    .map(|one| one.element.as_str())
    .chain(incident.symptom.iter().map(|one| one.element.as_str()))
    .collect();
    let healthy: BTreeSet<&str> = incident
        .must_stay_healthy
        .iter()
        .map(String::as_str)
        .collect();
    assert!(touched.is_disjoint(&healthy));
    let all: BTreeSet<&str> = touched.union(&healthy).copied().collect();
    assert_eq!(all, script.elements());
}

/// Checks every row against the one incident, and gives the listed failures that were seen, as
/// element and code.
fn failures_of_the_incident(
    incident: &Incident,
    script: &Script,
    rows: &[Row],
) -> BTreeSet<(String, String)> {
    let window = &incident.cause_window;
    let mut seen = BTreeSet::new();
    for (thread, placed) in place(script, rows) {
        // Iterations with a failure of the window, so far.
        let mut begun = BTreeSet::new();
        for one in &placed {
            let (row, element) = (one.row, one.slot.element.as_str());
            let is_request = one.slot.kind == ElementKind::Request;
            let itself = is_request && holds(window, row.start);
            if row.success {
                let symptoms = &incident.affected;
                let must_fail = itself && symptoms.iter().any(|one| one.element == element);
                assert!(!must_fail, "{thread}: {element} at {}", row.start);
                continue;
            }
            let from_window = if is_request {
                itself
            } else {
                // The controller's own requests decide, before or after its row.
                placed.iter().any(|other| {
                    other.iteration == one.iteration
                        && other.slot.kind == ElementKind::Request
                        && other.slot.element.starts_with(&format!("{element} > "))
                        && !other.row.success
                        && holds(window, other.row.start)
                })
            };
            if from_window {
                begun.insert(one.iteration);
            }
            let fails_as = |label: &str, code: &str| fits(label, &row.label) && row.code == code;
            let by_itself = match (&incident.symptom, is_request) {
                (Some(symptom), true) => {
                    symptom.element == element && fails_as(&symptom.label, &symptom.response_code)
                }
                _ => false,
            };
            let listed = match (from_window, is_request) {
                (true, true) => &incident.affected,
                (true, false) => &incident.failed_containers,
                (false, _) => &incident.consequences,
            };
            assert!(
                by_itself && from_window
                    || listed.iter().any(|one_listed| {
                        one_listed.element == element
                            && one_listed.kind == one.slot.kind
                            && fails_as(
                                &one_listed.label_pattern,
                                one_listed.response_code.as_deref().unwrap_or(""),
                            )
                    }),
                "{thread}: {element} fails with {:?} at {}",
                row.code,
                row.start
            );
            if !from_window {
                assert!(begun.contains(&one.iteration), "{thread}: {element}");
                let limit = incident.consequences_end_by.expect("an end");
                assert!(end(row) <= limit, "{thread}: {element}");
            }
            seen.insert((element.to_owned(), row.code.clone()));
        }
    }
    seen
}

#[test]
fn error_burst_and_outage_match_the_expected_results() {
    for scenario in [Scenario::ErrorBurst, Scenario::GeneralOutage] {
        let mut seen = BTreeSet::new();
        let mut listed = BTreeSet::new();
        for seed in SEEDS {
            let data = dataset(scenario, seed);
            let expected = expected(&data);
            let [incident] = expected.incidents.as_slice() else {
                panic!("exactly one incident");
            };
            assert_eq!(incident.kind, IncidentKind::Errors);
            let script = script(&data.script);
            assert_covers_the_script(incident, &script);
            let rows = rows(&data.results);
            seen.extend(failures_of_the_incident(incident, &script, &rows));
            let failures = [
                &incident.affected,
                &incident.consequences,
                &incident.failed_containers,
            ];
            listed.extend(failures.into_iter().flatten().map(|one| {
                let code = one.response_code.clone().unwrap_or_default();
                (one.element.clone(), code)
            }));
            let symptom = incident.symptom.iter();
            listed.extend(symptom.map(|one| (one.element.clone(), one.response_code.clone())));
        }
        assert_eq!(seen, listed, "{scenario:?}");
    }
}

#[test]
fn half_of_the_requests_for_a_product_fail_in_the_burst() {
    for seed in SEEDS {
        let data = dataset(Scenario::ErrorBurst, seed);
        let window = &expected(&data).incidents[0].cause_window;
        let rows = rows(&data.results);
        let (failed, all) = rows
            .iter()
            .filter(|row| row.label.starts_with("Get product ") && holds(window, row.start))
            .fold((0, 0), |(failed, all), row| {
                (failed + u32::from(!row.success), all + 1)
            });
        assert!(all >= 150, "{all}");
        let failing = rows.iter().filter(|row| !row.success);
        let threads: BTreeSet<&str> = failing.map(|row| row.thread.as_str()).collect();
        assert!(threads.len() >= 25, "not every shopper: {threads:?}");
        assert!(
            (40..=60).contains(&(failed * 100 / all)),
            "{failed} of {all}"
        );
    }
}

fn times_of_elements(data: &Dataset) -> BTreeMap<String, Vec<SignedDuration>> {
    let script = script(&data.script);
    let rows = rows(&data.results);
    let mut times: BTreeMap<String, Vec<SignedDuration>> = BTreeMap::new();
    for one in place(&script, &rows).into_values().flatten() {
        times
            .entry(one.slot.element.clone())
            .or_default()
            .push(one.row.elapsed);
    }
    times
}

#[test]
fn regression_is_slower_only_where_expected() {
    for seed in SEEDS {
        let data = dataset(Scenario::Regression, seed);
        let baseline = dataset(Scenario::CleanRun, seed);
        assert_eq!(data.script, baseline.script);
        assert_ne!(data.metrics, baseline.metrics);
        let expected = expected(&data);
        assert!(expected.incidents.is_empty());
        let against = expected.against_baseline.expect("a baseline");
        assert_eq!(against.scenario, "clean-run");
        let [incident] = against.incidents.as_slice() else {
            panic!("exactly one incident");
        };
        assert_eq!(incident.kind, IncidentKind::Latency);
        let steady = &expected.phases[1];
        let compared = (incident.cause_window.start, incident.cause_window.end);
        assert_eq!(compared, (steady.start, steady.end));
        assert_covers_the_script(incident, &script(&data.script));
        let slow: BTreeSet<&str> = incident
            .affected
            .iter()
            .map(|one| one.element.as_str())
            .collect();
        let before = times_of_elements(&baseline);
        for (element, after) in times_of_elements(&data) {
            let usual = before[&element].clone();
            // Other random numbers, not the same run with some rows changed.
            assert_ne!(usual, after, "{element}");
            let usual = median(usual);
            let due = if slow.contains(element.as_str()) {
                usual * 8 / 5
            } else {
                usual
            };
            assert_level(&element, "against the baseline", due, median(after), 5);
        }
    }
}

/// The median of the samples of each element that start in the window.
fn medians(data: &Dataset, inside: &Window) -> BTreeMap<String, SignedDuration> {
    let script = script(&data.script);
    let rows = rows(&data.results);
    let mut times: BTreeMap<String, Vec<SignedDuration>> = BTreeMap::new();
    for one in place(&script, &rows).into_values().flatten() {
        if holds(inside, one.row.start) {
            let element = one.slot.element.clone();
            times.entry(element).or_default().push(one.row.elapsed);
        }
    }
    times
        .into_iter()
        .map(|(element, times)| (element, median(times)))
        .collect()
}

/// The clean run between its ramp-up and its end.
fn usual(seed: u64) -> BTreeMap<String, SignedDuration> {
    let data = dataset(Scenario::CleanRun, seed);
    let steady = &expected(&data).phases[1];
    medians(&data, &window(steady.start, steady.end))
}

#[test]
fn response_times_of_load_only_rise_with_each_step() {
    for seed in SEEDS {
        let data = dataset(Scenario::LoadOnly, seed);
        assert!(rows(&data.results).iter().all(|row| row.success));
        let usual = usual(seed);
        let phases = expected(&data).phases;
        let steps = phases.iter().filter(|phase| phase.kind == PhaseKind::Step);
        for (number, step) in steps.enumerate() {
            let found = medians(&data, &window(step.start, step.end));
            let of_a_group = usual.keys().filter(|one| one.starts_with("TG_01")).count();
            assert_eq!(found.len(), (number + 1) * of_a_group);
            for (element, time) in found {
                let (_, name) = element.split_once(" > ").expect("a thread group");
                let usual = usual[&format!("TG_01 - Shoppers > {name}")];
                let due = match name {
                    "Set cart reference" => usual,
                    _ => usual * (4 + number as i32) / 4,
                };
                assert_level(&element, "with more users", due, time, 8);
            }
        }

        // Halfway up a climb, half of the new users are there.
        let script = script(&data.script);
        let rows = rows(&data.results);
        let climbs = phases.iter().filter(|phase| phase.kind == PhaseKind::Climb);
        for (number, climb) in climbs.enumerate() {
            let at = |seconds| {
                let at = climb.start.checked_add(SignedDuration::from_secs(seconds));
                at.expect("time")
            };
            let middle = window(at(45), at(75));
            let placed = place(&script, &rows);
            let requests = placed.values().flatten().filter(|one| {
                one.slot.kind == ElementKind::Request
                    && one.slot.label != "Set cart reference"
                    && holds(&middle, one.row.start)
            });
            let mut shares: Vec<f64> = requests
                .map(|one| {
                    let (_, name) = one.slot.element.split_once(" > ").expect("a thread group");
                    let usual = usual[&format!("TG_01 - Shoppers > {name}")];
                    one.row.elapsed.as_secs_f64() / usual.as_secs_f64()
                })
                .collect();
            shares.sort_by(f64::total_cmp);
            let share = shares[shares.len() / 2];
            let due = 1.125 + 0.25 * number as f64;
            assert!(
                (share / due - 1.0).abs() < 0.05,
                "{share} of the usual time"
            );
        }
    }
}

#[test]
fn pool_saturation_slows_down_what_is_expected() {
    for seed in SEEDS {
        let data = dataset(Scenario::PoolSaturation, seed);
        assert!(rows(&data.results).iter().all(|row| row.success));
        let expected = expected(&data);
        let [incident] = expected.incidents.as_slice() else {
            panic!("exactly one incident");
        };
        assert_eq!(incident.kind, IncidentKind::Sla);
        assert_eq!(incident.cause_window.end, expected.run.end);
        assert_covers_the_script(incident, &script(&data.script));
        let slow: BTreeSet<&str> = incident
            .affected
            .iter()
            .map(|one| one.element.as_str())
            .collect();
        let usual = usual(seed);
        let at = |seconds| {
            let start = incident.cause_window.start;
            let at = start.checked_add(SignedDuration::from_secs(seconds));
            at.expect("time")
        };
        let before = medians(&data, &window(expected.ramp_up_end, at(0)));
        // Halfway up, between one and six times.
        let climbing = medians(&data, &window(at(130), at(170)));
        let full = medians(&data, &window(at(300), expected.run.end));
        for (element, usual) in usual {
            // The login page, 40 ms of the login's 220, doesn't need the database.
            let times = match element.as_str() {
                one if !slow.contains(one) => (100, 100),
                "TG_01 - Shoppers > T01_Login" => (305, 509),
                _ => (350, 600),
            };
            assert_level(&element, "before", usual, before[&element], 10);
            assert_level(
                &element,
                "halfway",
                usual * times.0 / 100,
                climbing[&element],
                25,
            );
            assert_level(&element, "full", usual * times.1 / 100, full[&element], 8);
        }
    }
}

#[test]
fn phases_follow_the_threads() {
    for scenario in SCENARIOS {
        for seed in SEEDS {
            let data = dataset(scenario, seed);
            let expected = expected(&data);
            let kinds: Vec<PhaseKind> = expected.phases.iter().map(|one| one.kind).collect();
            let due: &[PhaseKind] = match scenario {
                Scenario::LoadOnly => &[
                    PhaseKind::RampUp,
                    PhaseKind::Step,
                    PhaseKind::Climb,
                    PhaseKind::Step,
                    PhaseKind::Climb,
                    PhaseKind::Step,
                ],
                _ => &[PhaseKind::RampUp, PhaseKind::Steady],
            };
            assert_eq!(kinds, due);
            assert_eq!(expected.phases[0].start, expected.run.start);
            assert_eq!(expected.phases[0].end, expected.ramp_up_end);
            let last = expected.phases.last().expect("a phase");
            assert_eq!(last.end, expected.run.end);
            for pair in expected.phases.windows(2) {
                assert_eq!(pair[0].end, pair[1].start);
            }

            let rows = rows(&data.results);
            let users = |from, until| {
                let inside = window(from, until);
                let rows = rows
                    .iter()
                    .filter(move |row| holds(&inside, end(row)) && !row.elapsed.is_zero());
                rows.map(|row| row.all_threads)
            };
            // A rise and a level after it, again and again.
            for pair in expected.phases.chunks(2) {
                let (rise, level) = (&pair[0], &pair[1]);
                let there: BTreeSet<u32> = users(level.start, level.end).collect();
                assert_eq!(there.len(), 1, "{there:?} from {}", level.start);
                // The last thread starts less than a bucket before the end of the rise.
                let bucket = SignedDuration::from_secs(10);
                let last = rise.end.checked_sub(bucket).expect("time");
                assert!(!users(rise.start, last).any(|one| there.contains(&one)));
                // The first one starts less than a bucket after its beginning.
                let first = rise.start.checked_add(bucket).expect("time");
                let before = users(expected.run.start, rise.start).max().unwrap_or(0);
                assert!(users(rise.start, first).any(|one| one > before));
            }
        }
    }
}

fn window(start: Timestamp, end: Timestamp) -> Window {
    Window { start, end }
}

/// The limits that some elements have of their own, and those of all under an empty name. Reads only what
/// `slas.yaml` uses, because the real reader comes with the command.
fn limits(yaml: &str) -> BTreeMap<String, BTreeMap<String, f64>> {
    let mut found: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    let mut element = String::new();
    for line in yaml.lines().filter(|line| !line.starts_with('#')) {
        let (name, value) = line.trim().rsplit_once(':').expect("a name and a value");
        if let Ok(value) = value.trim().parse() {
            let limits = found.entry(element.clone()).or_default();
            limits.insert(name.to_owned(), value);
        } else if line.starts_with(' ') {
            element = name.trim_matches('"').to_owned();
        } else {
            assert!(["default", "overrides"].contains(&name), "{name}");
        }
    }
    found
}

fn figure(metric: Metric, rows: &[&Row]) -> f64 {
    let count = rows.len() as f64;
    let mut times: Vec<i128> = rows.iter().map(|row| row.elapsed.as_millis()).collect();
    times.sort_unstable();
    match metric {
        Metric::AvgMs => times.iter().sum::<i128>() as f64 / count,
        Metric::P90Ms => times[(count * 0.9).ceil() as usize - 1] as f64,
        Metric::ErrorRate => rows.iter().filter(|row| !row.success).count() as f64 / count,
    }
}

#[test]
fn broken_limits_are_the_expected_ones() {
    let metrics = [
        (Metric::AvgMs, "avg_ms"),
        (Metric::P90Ms, "p90_ms"),
        (Metric::ErrorRate, "error_rate"),
    ];
    for scenario in SCENARIOS {
        for seed in SEEDS {
            let data = dataset(scenario, seed);
            let expected = expected(&data);
            let limits = limits(data.slas);
            let script = script(&data.script);
            let rows = rows(&data.results);
            let mut covered: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
            for one in place(&script, &rows).into_values().flatten() {
                if one.slot.controller.is_none() {
                    covered.entry(&one.slot.element).or_default().push(one.row);
                }
            }
            let outermost = script.groups.values().flatten();
            let outermost = outermost.filter(|slot| slot.controller.is_none());
            assert_eq!(covered.len(), outermost.count());
            let mut broken = BTreeMap::new();
            for (element, rows) in covered {
                let label = element.rsplit(" > ").next().expect("a name");
                let own = limits.get(label);
                let limit = |name| {
                    own.and_then(|own| own.get(name))
                        .unwrap_or(&limits[""][name])
                };
                for (metric, name) in metrics {
                    let breaks = |rows: &[&Row]| figure(metric, rows) > *limit(name);
                    let phases: Vec<PhaseKind> = expected
                        .phases
                        .iter()
                        .filter(|phase| {
                            let phase = window(phase.start, phase.end);
                            let inside: Vec<&Row> = rows
                                .iter()
                                .copied()
                                .filter(|row| holds(&phase, row.start))
                                .collect();
                            // Its thread group starts later.
                            if inside.is_empty() {
                                return false;
                            }
                            assert!(inside.len() >= 20, "{element}");
                            breaks(&inside)
                        })
                        .map(|phase| phase.kind)
                        .collect();
                    if breaks(&rows) {
                        broken.insert((element.to_owned(), metric), phases);
                    } else {
                        assert!(phases.is_empty(), "{element} {name}");
                    }
                }
            }
            let listed: BTreeMap<_, _> = expected
                .broken_limits
                .into_iter()
                .map(|one| ((one.element, one.metric), one.phases))
                .collect();
            assert_eq!(broken, listed, "{scenario:?} {seed}");
        }
    }
}

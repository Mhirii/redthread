//! Reads the generated files as an outsider would: the JMX as XML, the JTL and the metrics
//! as CSV. Nothing here looks inside the generator.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jiff::{SignedDuration, Timestamp};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use redthread_testgen::expected::{ElementKind, Expected, Failure};
use redthread_testgen::{Dataset, Scenario, generate};

const SEEDS: [u64; 3] = [1, 7, 4242];
const SCENARIOS: [Scenario; 2] = [Scenario::CleanRun, Scenario::LoginCascade];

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

struct Script {
    /// Thread group name to the rows one iteration writes, in order.
    groups: BTreeMap<String, Vec<Slot>>,
    disabled: Vec<String>,
    under_parent_sample: Vec<String>,
}

impl Script {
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
        groups: BTreeMap::new(),
        disabled: Vec::new(),
        under_parent_sample: Vec::new(),
    };
    for (group, tree) in pairs(plan_tree) {
        if group.tag != "ThreadGroup" {
            continue;
        }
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
    let refused = if one.slot.parent_sample { "401" } else { "" };
    assert_eq!(row.code, if failing == 0 { "200" } else { refused });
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
            assert_eq!(threads.len(), 35);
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
                assert!(row.all_threads <= 35);
            }
            assert!(rows.iter().any(|row| row.all_threads == 35));
        }
    }
}

#[test]
fn clean_run_has_no_failure_and_level_times() {
    for seed in SEEDS {
        let data = dataset(Scenario::CleanRun, seed);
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
fn metrics_follow_the_threads_in_local_time() {
    for scenario in SCENARIOS {
        let data = dataset(scenario, 1);
        let expected = expected(&data);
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
        let offset = expected.metrics_utc_offset.0;
        for (index, record) in records.iter().enumerate() {
            let local: jiff::civil::DateTime = record[0].parse().expect("local time");
            let at = offset.to_timestamp(local).expect("timestamp");
            let since = at.duration_since(expected.run.start);
            assert_eq!(since, SignedDuration::from_secs(10) * index as i32);
            if at >= expected.ramp_up_end {
                let cpu: f64 = record[1].parse().expect("cpu");
                let heap: u32 = record[2].parse().expect("heap");
                let pool: u32 = record[3].parse().expect("pool");
                assert!((44.0..=48.0).contains(&cpu), "{cpu}");
                assert!((630..=650).contains(&heap), "{heap}");
                assert!((8..=9).contains(&pool), "{pool}");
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
        let window = &incident.cause_window;
        let symptom = &incident.symptom;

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
                assert!(
                    end <= incident.consequences_end_by,
                    "{thread}: {}",
                    row.label
                );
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

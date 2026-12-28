//! Small scripts and results, written in the tests themselves.
#![allow(dead_code, reason = "each test file uses its own part")]

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::io::Cursor;

use redthread_core::ElementId;
use redthread_ingest::Limits;
use redthread_ingest::jmx::{self, Jmx};
use redthread_ingest::jtl::{self, Settings};
use redthread_script::{Labels, Match, Matcher, Script};

pub fn read(bytes: &[u8]) -> Jmx {
    jmx::read(Cursor::new(bytes), &Limits::JMX).expect("the script should be read")
}

/// An element with its properties and children, as JMeter writes it.
pub fn element(class: &str, name: &str, properties: &str, children: &[String]) -> String {
    let (class, enabled) = match class.strip_prefix('!') {
        Some(class) => (class, false),
        None => (class, true),
    };
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<{class} testname=\"{name}\" enabled=\"{enabled}\">{properties}</{class}>\n<hashTree>{}</hashTree>\n",
        children.concat()
    )
}

pub fn request(name: &str) -> String {
    element("HTTPSamplerProxy", name, "", &[])
}

pub fn controller(name: &str, children: &[String]) -> String {
    element("GenericController", name, "", children)
}

pub fn transaction(name: &str, children: &[String]) -> String {
    element("TransactionController", name, "", children)
}

/// With "Generate parent sample".
pub fn parent(name: &str, children: &[String]) -> String {
    let property = "<boolProp name=\"TransactionController.parent\">true</boolProp>";
    element("TransactionController", name, property, children)
}

pub fn group(name: &str, children: &[String]) -> String {
    element("ThreadGroup", name, "", children)
}

/// Runs the element with these names, from the test plan down.
pub fn module(name: &str, path: &[&str]) -> String {
    let mut names = String::from("<stringProp name=\"0\">Test Plan</stringProp>");
    for name in path {
        write!(names, "<stringProp name=\"1\">{name}</stringProp>").expect("a text takes any text");
    }
    let path =
        format!("<collectionProp name=\"ModuleController.node_path\">{names}</collectionProp>");
    element("ModuleController", name, &path, &[])
}

pub fn include(name: &str, file: &str) -> String {
    let path = format!("<stringProp name=\"IncludeController.includepath\">{file}</stringProp>");
    element("IncludeController", name, &path, &[])
}

pub fn jmx(plan: &[String]) -> Jmx {
    let plan = element("TestPlan", "Plan", "", plan);
    read(format!("<jmeterTestPlan><hashTree>{plan}</hashTree></jmeterTestPlan>").as_bytes())
}

pub fn script(plan: &[String]) -> Script {
    Script::new(&jmx(plan), &[]).expect("the script should be followed")
}

/// Names from the thread group down.
pub fn paths(script: &Script) -> HashMap<ElementId, String> {
    let mut paths: HashMap<ElementId, String> = HashMap::new();
    for element in &script.elements {
        let path = match element.parent {
            Some(parent) => format!("{} > {}", paths[&parent], element.name),
            None => element.name.clone(),
        };
        paths.insert(element.id, path);
    }
    paths
}

/// One row: start, elapsed, label, thread. A label that starts with `T:` is a transaction's.
pub type Line<'a> = (i64, i64, &'a str, &'a str);

pub fn csv(lines: &[Line]) -> String {
    let mut text =
        String::from("timeStamp,elapsed,label,responseMessage,threadName,dataType,success\n");
    for (start, elapsed, label, thread) in lines {
        let (label, message) = match label.strip_prefix("T:") {
            Some(label) => (
                label,
                "\"Number of samples in transaction : 1, number of failing samples : 0\"",
            ),
            None => (*label, "OK"),
        };
        let start = 1_770_000_000_000 + start;
        let data = if message == "OK" { "text" } else { "" };
        writeln!(
            text,
            "{start},{elapsed},{label},{message},{thread},{data},true"
        )
        .expect("a text takes any text");
    }
    text
}

pub type Answers = Vec<(String, Match)>;

/// The answer for each row, in the order of the file, with its label.
pub fn run(script: &Script, results: &[u8]) -> (Answers, Labels) {
    let mut matcher = Matcher::new(script);
    let mut labels = Vec::new();
    let mut answers = BTreeMap::new();
    jtl::read(Cursor::new(results), &Settings::default(), |row| {
        let number = labels.len() as u64;
        labels.push(row.label.to_owned());
        matcher.row(number, row, &mut |row, answer| {
            assert!(answers.insert(row, answer).is_none(), "one answer per row");
        });
    })
    .expect("the results should be read");
    let totals = matcher.finish(&mut |row, answer| {
        assert!(answers.insert(row, answer).is_none(), "one answer per row");
    });
    let count = |wanted: fn(&Match) -> bool| answers.values().filter(|one| wanted(one)).count();
    assert_eq!(answers.len(), labels.len());
    assert_eq!(
        totals.matched,
        count(|one| matches!(one, Match::Matched(_))) as u64
    );
    assert_eq!(
        totals.guessed,
        count(|one| matches!(one, Match::Guessed(_))) as u64
    );
    assert_eq!(
        totals.unmatched,
        count(|one| matches!(one, Match::Unmatched(_))) as u64
    );
    let answers = labels.into_iter().zip(answers.into_values()).collect();
    (answers, totals)
}

/// Each answer as text: the path of its element, with `~` for a guess, or the reason.
pub fn found(script: &Script, results: &[u8]) -> Vec<String> {
    let paths = paths(script);
    let shown = |(_, answer)| match answer {
        Match::Matched(id) => paths[&id].clone(),
        Match::Guessed(id) => format!("~{}", paths[&id]),
        Match::Unmatched(reason) => format!("{reason:?}"),
    };
    run(script, results).0.into_iter().map(shown).collect()
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

pub fn text(name: &str, value: &str) -> String {
    format!(
        "<stringProp name=\"{name}\">{}</stringProp>",
        escaped(value)
    )
}

pub fn texts(list: &[(&str, &str)]) -> String {
    list.iter().map(|(name, value)| text(name, value)).collect()
}

pub fn list(name: &str, items: &[String]) -> String {
    format!(
        "<collectionProp name=\"{name}\">{}</collectionProp>",
        items.concat()
    )
}

pub fn object(class: &str, properties: &[(&str, &str)]) -> String {
    format!(
        "<elementProp name=\"\" elementType=\"{class}\">{}</elementProp>",
        texts(properties)
    )
}

pub fn arguments(values: &[(&str, &str)]) -> String {
    let one = |(name, value): &(&str, &str)| {
        object(
            "Argument",
            &[("Argument.name", name), ("Argument.value", value)],
        )
    };
    let items: Vec<String> = values.iter().map(one).collect();
    list("Arguments.arguments", &items)
}

pub fn sent(values: &[(&str, &str)]) -> String {
    format!(
        "<elementProp name=\"HTTPsampler.Arguments\" elementType=\"Arguments\">{}</elementProp>",
        arguments(values)
    )
}

/// An HTTP request to this path, with what is attached to it.
pub fn get(name: &str, path: &str, attached: &[String]) -> String {
    let path = text("HTTPSampler.path", path);
    element("HTTPSamplerProxy", name, &path, attached)
}

pub fn regex(name: &str, more: &[(&str, &str)]) -> String {
    let mut properties = text("RegexExtractor.refname", name);
    if !more.iter().any(|(name, _)| name.ends_with(".default")) {
        properties += &text("RegexExtractor.default", "none");
    }
    if !more.iter().any(|(name, _)| name.ends_with("match_number")) {
        properties += &text("RegexExtractor.match_number", "1");
    }
    properties += &texts(more);
    element("RegexExtractor", "Extract", &properties, &[])
}

pub fn code(class: &str, script: &str) -> String {
    element(class, "Script", &text("script", script), &[])
}

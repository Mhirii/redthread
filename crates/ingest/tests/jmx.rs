use std::io::Cursor;

use proptest::prelude::*;
use redthread_ingest::jmx::{Element, Jmx, REMOVED, read};
use redthread_ingest::{Error, Limits};
use redthread_testgen::{Scenario, generate, samples, secrets};

fn parse(bytes: &[u8]) -> Result<Jmx, Error> {
    read(Cursor::new(bytes), &Limits::JMX)
}

fn child<'a>(element: &'a Element, name: &str) -> &'a Element {
    let mut found = element.children.iter().filter(|child| child.name == name);
    found.next().unwrap_or_else(|| panic!("no {name}"))
}

fn plan(content: &str) -> String {
    format!(r#"<jmeterTestPlan version="1.2"><hashTree>{content}</hashTree></jmeterTestPlan>"#)
}

#[test]
fn the_tree_is_the_one_in_the_file() {
    let jmx = parse(samples::SCRIPT).unwrap();
    let [plan] = &jmx.elements[..] else {
        panic!("one test plan");
    };
    assert_eq!(
        (plan.class.as_str(), plan.name.as_str()),
        ("TestPlan", "Structure sample")
    );
    let names: Vec<_> = plan
        .children
        .iter()
        .map(|child| (child.class.as_str(), child.name.as_str(), child.enabled))
        .collect();
    assert_eq!(
        names,
        [
            ("Arguments", "User Defined Variables", true),
            ("ResponseAssertion", "No error page", true),
            ("TestFragmentController", "Login steps", false),
            ("SetupThreadGroup", "setUp - Warm up", true),
            ("ThreadGroup", "TG_01 - Buyers", true),
            ("ThreadGroup", "TG_99 - Parts, never run alone", false),
            ("PostThreadGroup", "tearDown - Clean up", true),
        ]
    );
    let variables = plan.property("TestPlan.user_defined_variables").unwrap();
    assert_eq!(variables.properties()[0].name, "Arguments.arguments");
    let buyers = child(plan, "TG_01 - Buyers");
    let loops = buyers.property("ThreadGroup.main_controller").unwrap();
    assert_eq!(loops.text("LoopController.loops"), Some("2"));
    assert_eq!(
        buyers.text("ThreadGroup.num_threads"),
        Some("${__P(threads,${buyers})}")
    );
    assert_eq!(
        buyers.text("ThreadGroup.on_sample_error"),
        Some("startnextloop")
    );
    let order = child(buyers, "T20_Order");
    assert_eq!(order.text("TransactionController.parent"), Some("true"));
    let confirm = child(child(order, "T22_Confirm"), "POST /confirm");
    assert_eq!(confirm.short_class(), "HTTPSamplerProxy");
    let path = child(buyers, "Basket (module)")
        .property("ModuleController.node_path")
        .unwrap();
    let path: Vec<_> = path
        .properties()
        .iter()
        .map(|part| part.value.as_text())
        .collect();
    assert_eq!(
        path,
        [
            Some("Test Plan"),
            Some("Structure sample"),
            Some("TG_99 - Parts, never run alone"),
            Some("Basket")
        ]
    );
    let text = std::str::from_utf8(samples::SCRIPT).unwrap();
    let line = text
        .lines()
        .position(|line| line.contains(r#"testname="T20_Order""#));
    assert_eq!(order.line, line.unwrap() as u64 + 1);
}

#[test]
fn escaped_text_reads_as_written() {
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let jmx = parse(&data.script).unwrap();
    assert_eq!(jmx.elements[0].name, r#"Shop <load> & "checkout" test"#);
    let content = plan(
        "<A testname='a'><stringProp name='x'>1 &lt;&#65;&#x0; <![CDATA[<b>]]></stringProp></A><hashTree/>",
    );
    let jmx = parse(content.as_bytes()).unwrap();
    assert_eq!(jmx.elements[0].text("x"), Some("1 <A\u{fffd} <b>"));
}

#[test]
fn a_wrong_utf_16_declaration_is_ignored() {
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n{}",
        plan("<A testname='été'/><hashTree/>")
    );
    let jmx = parse(content.as_bytes()).unwrap();
    assert_eq!(jmx.elements[0].name, "été");
}

#[test]
fn no_planted_credential_survives() {
    let jmx = parse(secrets::SCRIPT.as_bytes()).unwrap();
    let everything = format!("{jmx:?}");
    for (place, secret) in secrets::PLANTED {
        assert!(
            secrets::SCRIPT.contains(secret),
            "{place} isn't in the file"
        );
        assert!(!everything.contains(secret), "{place}");
    }
    assert!(!everything.contains("planted"));
    assert!(everything.contains(REMOVED));
    for reference in secrets::REFERENCES {
        // As `Debug` writes it.
        let escaped = reference.replace('"', "\\\"");
        assert!(everything.contains(&escaped), "{reference}");
    }
}

#[test]
fn errors_never_quote_the_file() {
    let whole = secrets::SCRIPT.as_bytes();
    for end in (0..whole.len()).step_by(37) {
        let error = parse(&whole[..end]).unwrap_err();
        assert!(!format!("{error} {error:?}").contains("planted"), "{end}");
    }
}

#[test]
fn every_error_says_where() {
    let limits = Limits {
        value_bytes: 100,
        depth: 5,
        ..Limits::JMX
    };
    let error = |content: &str| read(Cursor::new(content), &limits).unwrap_err();
    assert_eq!(error("not xml"), Error::NotAJmx { line: 1 });
    assert_eq!(
        error("<!-- x -->\n<html></html>"),
        Error::NotAJmx { line: 2 }
    );
    assert_eq!(
        error("<?xml version='1.0'?>\n\n<!DOCTYPE a>\n<jmeterTestPlan/>"),
        Error::Doctype { line: 3 }
    );
    assert_eq!(
        error(&plan("\n<a>\n<b>\n<c>\n<d>\n<e/></d></c></b></a>")),
        Error::TooDeep { line: 5, limit: 5 }
    );
    let long = "x".repeat(101);
    assert_eq!(
        error(&plan(&format!("\n<A testname='{long}'/>"))),
        Error::ValueTooLong {
            line: 2,
            limit: 100
        }
    );
    assert_eq!(
        error(&plan(&format!("<A>\n<p>{long}</p></A>"))),
        Error::ValueTooLong {
            line: 2,
            limit: 100
        }
    );
    assert_eq!(
        error("<jmeterTestPlan>\n<a>\n</b>"),
        Error::BrokenXml { line: 3 }
    );
    assert_eq!(
        error("<jmeterTestPlan>\n&nope;"),
        Error::BrokenXml { line: 2 }
    );
}

#[test]
fn a_very_long_class_with_many_properties_is_quick() {
    let class = "x".repeat(1_000_000);
    let content = plan(&format!(
        "<A><elementProp name='a' elementType='{class}'>{}</elementProp></A><hashTree/>",
        "<p name='b'>c</p>".repeat(20_000)
    ));
    let started = std::time::Instant::now();
    parse(content.as_bytes()).unwrap();
    assert!(started.elapsed().as_secs() < 30);
}

proptest! {
    #[test]
    fn any_bytes_give_a_result(bytes in prop::collection::vec(any::<u8>(), 0..400)) {
        let _ = parse(&bytes);
    }

    #[test]
    fn any_text_in_any_place_gives_a_result(
        name in r#"(password|token|key|x)[ -~]{0,20}"#,
        text in r#"([ -~\n«é]|password|\$\{|\}|token=|Bearer |://|\\"|<a|value="){0,40}"#,
    ) {
        let escape = |text: &str| quick_xml::escape::escape(text).into_owned();
        let content = plan(&format!(
            "<A testname='{0}'><stringProp name='{0}'>{1}</stringProp><stringProp name='script'>{1}</stringProp></A><hashTree/>",
            escape(&name), escape(&text)
        ));
        parse(content.as_bytes()).unwrap();
    }

    #[test]
    fn a_credential_is_found_whatever_is_around_it(
        before in r#"([a-z0-9,;{}\[\]()<>|/ \n]|\$\{x\}|"a":"b",){0,20}"#,
        form in prop::sample::select(vec![
            r#""password":"planted""#,
            r#""token": "planted""#,
            "<password>planted</password>",
            " password=planted",
            "&api_key=planted&",
            " Authorization: Bearer planted\n",
            r#"\"token\":\"planted\""#,
            "&lt;password&gt;planted&lt;/password&gt;",
            "&quot;token&quot;:&quot;planted&quot;",
        ]),
        after in r#"[ -~\n]{0,20}"#,
    ) {
        let text = format!("{before}{form}{after}");
        let escaped = quick_xml::escape::escape(&text).into_owned();
        let content = plan(&format!("<A><p name='x'>{escaped}</p></A><hashTree/>"));
        let jmx = parse(content.as_bytes()).unwrap();
        prop_assert!(!format!("{jmx:?}").contains("planted"), "{}", text);
    }
}

//! What the script checks on its responses.

use std::time::Duration;

use redthread_core::{Check, Comparison, Order, ResponsePart};
use redthread_ingest::jmx::{Element, Value};

use crate::variables::Variables;

// From JMeter's `ResponseAssertion`, whose settings are added up in one number.
const MATCHES: u32 = 1;
const NOT: u32 = 1 << 2;
const EQUALS: u32 = 1 << 3;
const SUBSTRING: u32 = 1 << 4;
const ANY: u32 = 1 << 5;

/// `None` when the element isn't an assertion.
pub(crate) fn check(element: &Element, variables: &Variables) -> Option<Check> {
    let text = |name: &str| element.text(name).unwrap_or_default();
    let is = |name: &str| element.text(name) == Some("true");
    Some(match element.short_class() {
        "ResponseAssertion" => response(element),
        "DurationAssertion" => Check::Duration {
            at_most: variables.setting(text("DurationAssertion.duration"), |text| {
                let millis = text.parse::<u32>().ok()?;
                Some(Duration::from_millis(millis.into()))
            }),
        },
        "SizeAssertion" => Check::Size {
            bytes: variables.setting(text("SizeAssertion.size"), |text| text.parse().ok()),
            order: match text("SizeAssertion.operator") {
                "2" => Order::NotEqual,
                "3" => Order::More,
                "4" => Order::Less,
                "5" => Order::AtLeast,
                "6" => Order::AtMost,
                _ => Order::Equal,
            },
        },
        "JSONPathAssertion" | "JMESPathAssertion" => Check::Query {
            query: text("JSON_PATH").to_owned(),
            expected: is("JSONVALIDATION").then(|| {
                if is("EXPECT_NULL") {
                    "null".to_owned()
                } else {
                    text("EXPECTED_VALUE").to_owned()
                }
            }),
            negated: is("INVERT"),
        },
        "XPathAssertion" | "XPath2Assertion" => Check::Query {
            query: text("XPath.xpath").to_owned(),
            expected: None,
            negated: is("XPath.negate"),
        },
        "JSR223Assertion" | "BeanShellAssertion" | "BSFAssertion" => Check::Script,
        name if name.contains("Assertion") => Check::Other(name.to_owned()),
        _ => return None,
    })
}

fn response(element: &Element) -> Check {
    let settings = element
        .text("Assertion.test_type")
        .and_then(|text| text.parse::<u32>().ok())
        .unwrap_or_default();
    let on = |setting: u32| settings & setting != 0;
    let variable = (element.text("Assertion.scope") == Some("variable"))
        .then(|| element.text("Scope.variable").unwrap_or_default());
    let of = match (variable, element.text("Assertion.test_field")) {
        (Some(name), _) => ResponsePart::Variable(name.to_owned()),
        (_, Some("Assertion.response_code")) => ResponsePart::Code,
        (_, Some("Assertion.response_message")) => ResponsePart::Message,
        (_, Some("Assertion.response_headers")) => ResponsePart::Headers,
        (_, Some("Assertion.request_headers")) => ResponsePart::RequestHeaders,
        (_, Some("Assertion.request_data")) => ResponsePart::RequestBody,
        (_, Some("Assertion.sample_label")) => ResponsePart::Url,
        _ => ResponsePart::Body,
    };
    let how = if on(EQUALS) {
        Comparison::Equals
    } else if on(SUBSTRING) {
        Comparison::Substring
    } else if on(MATCHES) {
        Comparison::Matches
    } else {
        Comparison::Contains
    };
    // JMeter itself writes the name without its second t.
    let texts = element
        .property("Asserion.test_strings")
        .or_else(|| element.property("Assertion.test_strings"))
        .map_or(&[][..], Value::properties)
        .iter()
        .filter_map(|text| text.value.as_text().map(str::to_owned))
        .collect();
    Check::Response {
        of,
        how,
        negated: on(NOT),
        any: on(ANY),
        texts,
    }
}

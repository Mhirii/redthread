//! What the script checks on its responses.

use std::time::Duration;

use redthread_core::{
    Check, CheckedResults, Comparison, Expected, Order, QueryLanguage, ResponsePart,
};
use redthread_ingest::jmx::{Element, Value};

use crate::variables::Variables;

// From JMeter's `ResponseAssertion`, whose settings are added up in one number.
const CONTAINS: u32 = 1 << 1;
const NOT: u32 = 1 << 2;
const EQUALS: u32 = 1 << 3;
const SUBSTRING: u32 = 1 << 4;
const ANY: u32 = 1 << 5;

/// JMeter's own ones, and those of plugins that follow its names.
pub(crate) fn is_assertion(element: &Element) -> bool {
    element.short_class().contains("Assertion")
}

pub(crate) fn results(element: &Element) -> CheckedResults {
    match element.text("Assertion.scope") {
        Some("children") => CheckedResults::Nested,
        Some("all") => CheckedResults::Both,
        _ => CheckedResults::Own,
    }
}

pub(crate) fn check(element: &Element, variables: &Variables) -> Check {
    let text = |name: &str| element.text(name).unwrap_or_default();
    let is = |name: &str| element.text(name) == Some("true");
    match element.short_class() {
        "ResponseAssertion" => response(element),
        "DurationAssertion" => Check::Duration {
            at_most: variables.setting(text("DurationAssertion.duration"), |text| {
                let millis = text.parse::<u32>().ok()?;
                Some(Duration::from_millis(millis.into()))
            }),
        },
        "SizeAssertion" => Check::Size {
            of: variable(element).unwrap_or(match text("Assertion.test_field") {
                "SizeAssertion.response_data" => ResponsePart::Body,
                "SizeAssertion.response_headers" => ResponsePart::Headers,
                "SizeAssertion.response_code" => ResponsePart::Code,
                "SizeAssertion.response_message" => ResponsePart::Message,
                _ => ResponsePart::Whole,
            }),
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
        "JSONPathAssertion" => json(element, QueryLanguage::JsonPath, "JSON_PATH"),
        "JMESPathAssertion" => json(element, QueryLanguage::JmesPath, "JMES_PATH"),
        "XPathAssertion" | "XPath2Assertion" => Check::Query {
            language: QueryLanguage::XPath,
            of: variable(element).unwrap_or(ResponsePart::Body),
            query: text("XPath.xpath").to_owned(),
            expected: None,
            negated: is("XPath.negate"),
        },
        "JSR223Assertion" | "BeanShellAssertion" | "BSFAssertion" => Check::Script,
        name => Check::Other(name.to_owned()),
    }
}

fn json(element: &Element, language: QueryLanguage, query: &str) -> Check {
    let text = |name: &str| element.text(name).unwrap_or_default();
    let is = |name: &str| element.text(name) == Some("true");
    let expected = || {
        if is("EXPECT_NULL") {
            return Expected {
                how: Comparison::Equals,
                text: "null".to_owned(),
            };
        }
        Expected {
            // On unless it is switched off, in the scripts of older versions too.
            how: if text("ISREGEX") == "false" {
                Comparison::Equals
            } else {
                Comparison::Matches
            },
            text: text("EXPECTED_VALUE").to_owned(),
        }
    };
    Check::Query {
        language,
        of: ResponsePart::Body,
        query: text(query).to_owned(),
        expected: is("JSONVALIDATION").then(expected),
        negated: is("INVERT"),
    }
}

/// The variable that is checked in place of the response.
fn variable(element: &Element) -> Option<ResponsePart> {
    (element.text("Assertion.scope") == Some("variable")).then(|| {
        let name = element.text("Scope.variable").unwrap_or_default();
        ResponsePart::Variable(name.to_owned())
    })
}

fn response(element: &Element) -> Check {
    let settings = element
        .text("Assertion.test_type")
        .and_then(|text| text.parse::<u32>().ok())
        .unwrap_or_default();
    let on = |setting: u32| settings & setting != 0;
    let field = element.text("Assertion.test_field").unwrap_or_default();
    let of = variable(element).unwrap_or(match field {
        "Assertion.response_data" | "Assertion.response_data_as_document" => ResponsePart::Body,
        "Assertion.response_code" => ResponsePart::Code,
        "Assertion.response_message" => ResponsePart::Message,
        "Assertion.response_headers" => ResponsePart::Headers,
        "Assertion.request_headers" => ResponsePart::RequestHeaders,
        "Assertion.request_data" => ResponsePart::RequestBody,
        _ => ResponsePart::Url,
    });
    // In JMeter's own order.
    let how = if on(CONTAINS) {
        Comparison::Contains
    } else if on(EQUALS) {
        Comparison::Equals
    } else if on(SUBSTRING) {
        Comparison::Substring
    } else {
        Comparison::Matches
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

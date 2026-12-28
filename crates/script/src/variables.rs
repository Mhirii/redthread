//! Values that the script itself gives to its variables.

use std::collections::HashMap;

use redthread_core::Setting;
use redthread_ingest::jmx::{Element, Property, REMOVED};

use crate::names::{Piece, pieces};

/// Variables can hold each other. These stop a chain that never ends or keeps doubling.
const DEPTH: usize = 20;
const STEPS: usize = 1_000;
const LENGTH: usize = 10_000;

#[derive(Default)]
pub(crate) struct Variables<'a>(HashMap<&'a str, &'a str>);

impl<'a> Variables<'a> {
    /// From the test plan and every enabled User Defined Variables element. JMeter reads them
    /// all before the test starts, wherever they are, and the last value of a name stays.
    pub(crate) fn of(elements: &'a [Element]) -> Self {
        let mut variables = Self::default();
        variables.collect(elements);
        variables
    }

    fn collect(&mut self, elements: &'a [Element]) {
        for element in elements.iter().filter(|element| element.enabled) {
            match element.short_class() {
                "TestPlan" => {
                    if let Some(own) = element.property("TestPlan.user_defined_variables") {
                        self.add(own.properties());
                    }
                }
                "Arguments" => self.add(&element.properties),
                _ => {}
            }
            self.collect(&element.children);
        }
    }

    fn add(&mut self, properties: &'a [Property]) {
        let list = properties
            .iter()
            .find(|property| property.name == "Arguments.arguments");
        for one in list.map_or(&[][..], |list| list.value.properties()) {
            let value = one.value.text("Argument.value").unwrap_or_default();
            if let Some(name) = one.value.text("Argument.name") {
                self.0.insert(name, value);
            }
        }
    }

    /// The text without its references. `None` when only the test knew one of them.
    pub(crate) fn resolve(&self, text: &str) -> Option<String> {
        let mut steps = STEPS;
        self.expand(text, DEPTH, &mut steps)
    }

    fn expand(&self, text: &str, depth: usize, steps: &mut usize) -> Option<String> {
        *steps = steps.checked_sub(1)?;
        let depth = depth.checked_sub(1)?;
        let mut whole = String::new();
        for piece in pieces(text) {
            match piece {
                Piece::Text(text) => whole.push_str(&text),
                Piece::Reference(inside) => {
                    let value = match inside.strip_prefix("__") {
                        Some(call) => default(call)?,
                        None => self.0.get(inside.trim())?,
                    };
                    whole.push_str(&self.expand(value, depth, steps)?);
                }
            }
            if whole.len() > LENGTH {
                return None;
            }
        }
        (!whole.contains(REMOVED)).then_some(whole)
    }

    pub(crate) fn setting<T>(
        &self,
        written: &str,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Setting<T> {
        Setting {
            value: self.resolve(written).and_then(|text| read(text.trim())),
            written: written.to_owned(),
        }
    }
}

/// What a call to read a property gives when nobody set it on the command line.
fn default(call: &str) -> Option<&str> {
    let (function, rest) = call.split_once('(').unwrap_or((call, ""));
    let arguments = arguments(rest.strip_suffix(')').unwrap_or(rest));
    match function {
        // JMeter's own default is 1.
        "P" => Some(arguments.get(1).copied().unwrap_or("1")),
        // Its second argument is the variable that keeps the value.
        "property" => arguments.get(2).copied(),
        _ => None,
    }
}

/// Splits at the commas that aren't inside a reference.
fn arguments(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut inside = 0_usize;
    let mut start = 0;
    let mut escaped = false;
    for (at, letter) in text.char_indices() {
        match letter {
            _ if escaped => {}
            '{' => inside += 1,
            '}' => inside = inside.saturating_sub(1),
            ',' if inside == 0 => {
                found.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
        escaped = letter == '\\' && !escaped;
    }
    found.push(text[start..].trim());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_the_script_gives() {
        let variables = Variables(HashMap::from([
            ("users", "25"),
            ("again", "${users}"),
            ("me", "${me}"),
            ("twice", "${more}${more}"),
            ("more", "${twice}${twice}"),
            ("secret", REMOVED),
        ]));
        let cases = [
            ("10", Some("10")),
            ("${users}", Some("25")),
            ("${again}0", Some("250")),
            ("${__P(threads,10)}", Some("10")),
            ("${__P(threads, ${users})}", Some("25")),
            ("${__P(threads)}", Some("1")),
            ("${__property(threads,kept,7)}", Some("7")),
            ("${__property(threads)}", None),
            ("${__Random(1,5)}", None),
            ("${unknown}", None),
            ("${me}", None),
            ("${twice}", None),
            ("${secret}", None),
        ];
        for (text, expected) in cases {
            assert_eq!(variables.resolve(text).as_deref(), expected, "{text}");
        }
    }
}

//! Values that the script itself gives to its variables.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use redthread_core::Setting;
use redthread_ingest::jmx::{Property, REMOVED};

use crate::names::{Piece, pieces};

/// Variables can hold each other. These stop a chain that never ends or keeps doubling.
const DEPTH: usize = 20;
const STEPS: usize = 1_000;
const LENGTH: usize = 10_000;
/// Bytes read for all values together.
const READ: usize = 100_000_000;

#[derive(Default)]
pub(crate) struct Variables<'a> {
    values: HashMap<&'a str, &'a str>,
    read: Cell<usize>,
}

impl<'a> Variables<'a> {
    /// Adds one list. JMeter reads them all before the test starts, wherever they are, and the
    /// last list with a name wins. In a list, the first one does.
    pub(crate) fn add(&mut self, list: &'a [Property]) {
        let mut own = HashSet::new();
        for one in list {
            let value = one.value.text("Argument.value").unwrap_or_default();
            if let Some(name) = one.value.text("Argument.name")
                && own.insert(name)
            {
                self.values.insert(name, value);
            }
        }
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &'a str> {
        self.values.keys().copied()
    }

    /// The text without its references. `None` when only the test knew one of them.
    pub(crate) fn resolve(&self, text: &str) -> Option<String> {
        self.expand(text, true, DEPTH, &mut STEPS.clone())
    }

    /// The same, and `None` too when the command line may have given another value.
    pub(crate) fn resolve_fixed(&self, text: &str) -> Option<String> {
        self.expand(text, false, DEPTH, &mut STEPS.clone())
    }

    fn expand(
        &self,
        text: &str,
        defaults: bool,
        depth: usize,
        steps: &mut usize,
    ) -> Option<String> {
        *steps = steps.checked_sub(1)?;
        let depth = depth.checked_sub(1)?;
        self.read.set(self.read.get().saturating_add(text.len()));
        if self.read.get() > READ {
            return None;
        }
        let mut whole = String::new();
        for piece in pieces(text) {
            match piece {
                Piece::Text(text) => whole.push_str(&text),
                Piece::Reference(inside) => {
                    let value = match inside.strip_prefix("__") {
                        Some(call) if defaults => default(call)?,
                        Some(_) => return None,
                        None => self.values.get(inside)?,
                    };
                    whole.push_str(&self.expand(value, defaults, depth, steps)?);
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
        // Its second argument is the variable that keeps the value. Without a third one it gives
        // the property's name, which says nothing.
        "property" => arguments.get(2).copied(),
        _ => None,
    }
}

/// Splits at the commas that aren't inside a reference.
pub(crate) fn arguments(text: &str) -> Vec<&str> {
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
        let values = HashMap::from([
            ("users", "25"),
            ("again", "${users}"),
            ("me", "${me}"),
            ("twice", "${more}${more}"),
            ("more", "${twice}${twice}"),
            ("secret", REMOVED),
            ("loops", "${__P(loops,1)}"),
        ]);
        let variables = Variables {
            values,
            read: Cell::new(0),
        };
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
            ("${ users }", None),
            ("${me}", None),
            ("${twice}", None),
            ("${secret}", None),
        ];
        for (text, expected) in cases {
            assert_eq!(variables.resolve(text).as_deref(), expected, "{text}");
        }
        for (text, expected) in [
            ("${again}0", Some("250")),
            ("${__P(threads,10)}", None),
            ("${loops}", None),
        ] {
            let found = variables.resolve_fixed(text);
            assert_eq!(found.as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn long_values_used_many_times_come_to_an_end() {
        let long = format!("${{__P({},)}}", "x".repeat(READ / 100));
        let many = "${v}".repeat(500);
        let values = HashMap::from([("v", long.as_str()), ("w", many.as_str()), ("n", "1")]);
        let variables = Variables {
            values,
            read: Cell::new(0),
        };
        assert_eq!(variables.resolve("${n}").as_deref(), Some("1"));
        assert_eq!(variables.resolve("${w}"), None);
        assert_eq!(variables.resolve("${n}"), None);
    }
}

//! Names and values as written in a script, where `${...}` stands for something only the test
//! knew.

use std::borrow::Cow;

use memchr::memmem;
use redthread_ingest::jmx::REMOVED;

use crate::work::Work;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece<'a> {
    Text(Cow<'a, str>),
    /// What is between `${` and its `}`: a variable, or a function call.
    Reference(&'a str),
}

/// Splits a text at its references, which can hold others: `${__P(threads,${buyers})}`.
pub(crate) fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut rest = text;
    let mut plain = Cow::Borrowed("");
    let mut references = false;
    while let Some(at) = rest.find("${") {
        // A backslash makes the dollar an ordinary one.
        if let Some(before) = rest[..at].strip_suffix('\\') {
            plain.to_mut().push_str(before);
            plain.to_mut().push('$');
            rest = &rest[at + 1..];
            continue;
        }
        let Some(length) = closing(&rest[at + 2..]) else {
            break;
        };
        join(&mut plain, &rest[..at]);
        if !plain.is_empty() {
            found.push(Piece::Text(std::mem::take(&mut plain)));
        }
        references = true;
        found.push(Piece::Reference(&rest[at + 2..at + 2 + length]));
        rest = &rest[at + 3 + length..];
    }
    if !references {
        // JMeter leaves such a text as it is, backslashes too.
        return if text.is_empty() {
            Vec::new()
        } else {
            vec![Piece::Text(Cow::Borrowed(text))]
        };
    }
    join(&mut plain, rest);
    if !plain.is_empty() {
        found.push(Piece::Text(plain));
    }
    found
}

fn join<'a>(plain: &mut Cow<'a, str>, more: &'a str) {
    if plain.is_empty() {
        *plain = Cow::Borrowed(more);
    } else if !more.is_empty() {
        plain.to_mut().push_str(more);
    }
}

/// Where the `}` of a reference is, given what follows its `${`. In the arguments of a function,
/// other braces are text, and only the `)` after them ends it.
fn closing(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let function = text.starts_with("__");
    let mut inside = 0_usize;
    let mut parentheses = 0_usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'$' if bytes.get(at + 1) == Some(&b'{') => {
                inside += 1;
                at += 1;
            }
            b'}' if inside > 0 => inside -= 1,
            b'}' if parentheses == 0 => return Some(at),
            b'(' if function && inside == 0 => parentheses += 1,
            b')' if inside == 0 => parentheses = parentheses.saturating_sub(1),
            _ => {}
        }
        at += 1;
    }
    None
}

/// What the labels of an element look like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pattern {
    /// The texts between the references. A name without references has one.
    texts: Vec<String>,
    weight: usize,
    open: bool,
}

impl Pattern {
    pub(crate) fn new(name: &str) -> Self {
        let mut texts = vec![String::new()];
        for piece in pieces(name) {
            match piece {
                Piece::Reference(_) => texts.push(String::new()),
                Piece::Text(text) => {
                    // A credential stood here, and the results still have it.
                    for (index, part) in text.split(REMOVED).enumerate() {
                        if index > 0 {
                            texts.push(String::new());
                        }
                        if let Some(last) = texts.last_mut() {
                            last.push_str(part);
                        }
                    }
                }
            }
        }
        let has_word = |text: &String| text.contains(char::is_alphanumeric);
        Self {
            weight: texts.iter().map(String::len).sum(),
            open: texts.len() > 1 && !texts.iter().any(has_word),
            texts,
        }
    }

    /// The label, when it is always the same.
    pub(crate) fn fixed(&self) -> Option<&str> {
        match &self.texts[..] {
            [text] => Some(text),
            _ => None,
        }
    }

    /// Nothing but references, so it says nothing about the label.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// How much of the label it fixes.
    pub(crate) fn weight(&self) -> usize {
        self.weight
    }

    /// Whether a test can write this label. Also false when there is no work left.
    pub(crate) fn fits(&self, label: &str, work: &Work) -> bool {
        // Without this, names much longer than any label would be read for each one.
        let steps = if self.weight > label.len() {
            2
        } else {
            5 + self.weight / 10
        };
        if !work.spend(steps) || self.weight > label.len() {
            return false;
        }
        let [first, middle @ .., last] = &self.texts[..] else {
            return self.fixed() == Some(label);
        };
        let Some(mut rest) = label
            .strip_prefix(first.as_str())
            .and_then(|rest| rest.strip_suffix(last.as_str()))
        else {
            return false;
        };
        // The earliest place for each text leaves the most room for the next ones.
        for text in middle {
            let found = memmem::find(rest.as_bytes(), text.as_bytes());
            let read = found.unwrap_or(rest.len());
            let (true, Some(at)) = (work.spend(15 + text.len() + read / 2), found) else {
                return false;
            };
            rest = &rest[at + text.len()..];
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(name: &str) -> Vec<String> {
        let shown = |piece| match piece {
            Piece::Text(text) => format!("'{text}'"),
            Piece::Reference(inside) => inside.to_owned(),
        };
        pieces(name).into_iter().map(shown).collect()
    }

    #[test]
    fn references_are_found() {
        assert_eq!(texts("Item 101"), ["'Item 101'"]);
        assert_eq!(
            texts("Item ${id} of ${n}"),
            ["'Item '", "id", "' of '", "n"]
        );
        assert_eq!(texts("${__P(a,${b})}!"), ["__P(a,${b})", "'!'"]);
        assert_eq!(texts("${__groovy(\"\\}\")}"), ["__groovy(\"\\}\")"]);
        assert_eq!(texts("a \\${b} ${c}"), ["'a ${b} '", "c"]);
        assert_eq!(texts("a \\${b}"), ["'a \\${b}'"]);
        assert_eq!(texts("never ${closed"), ["'never ${closed'"]);
        let call = "__groovy((1..3).collect { it }.join(\"-\"))";
        assert_eq!(texts(&format!("${{{call}}}!")), [call, "'!'"]);
        assert_eq!(texts("${a(b}"), ["a(b"]);
        assert_eq!(texts(""), Vec::<String>::new());
    }

    #[test]
    fn patterns_fit_what_a_test_can_write() {
        let fits = |name: &str, label: &str| Pattern::new(name).fits(label, &Work::new());
        assert!(fits("Item ${id}", "Item 101"));
        assert!(fits("Item ${id}", "Item "));
        // JMeter leaves a variable that has no value as it is.
        assert!(fits("Item ${id}", "Item ${id}"));
        assert!(!fits("Item ${id}", "Items 101"));
        assert!(fits("${a}-${b}-${c}", "1-2-3"));
        assert!(!fits("${a}-${b}-${c}", "1-23"));
        assert!(fits("GET /${a}/x/${b}/x", "GET /x/x/x/x"));
        assert!(!fits("aa${x}aa", "aaa"));
        assert!(fits("Item", "Item"));
        assert!(!fits("Item", "Item 1"));
        assert!(fits(
            &format!("GET /a?token={REMOVED}&b=1"),
            "GET /a?token=xyz&b=1"
        ));
    }

    #[test]
    fn a_name_of_references_only_is_open() {
        let open = |name: &str| Pattern::new(name).is_open();
        assert!(open("${a}"));
        assert!(open("${a} - ${b}"));
        assert!(!open("${a} b"));
        assert!(!open("a"));
        assert!(!open("-"));
    }
}

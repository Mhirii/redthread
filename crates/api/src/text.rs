//! The lines an operator replaces. The front end's own lines are in web/src/text/en.json. See
//! "Text" in docs/architecture.md.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use redthread_core::{ClueWords, FullWords, GuessWords, HypothesisWords, IncidentWords};
use redthread_service::{ReportWords, ServiceError};
use serde_json::Value;

#[expect(
    clippy::expect_used,
    reason = "both files are part of the build, and a test reads them"
)]
static ORIGINAL: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../web/src/text/en.json")).expect("en.json is JSON")
});

/// The page still works without these. Any other line can be reworded but not emptied.
#[expect(
    clippy::expect_used,
    reason = "both files are part of the build, and a test reads them"
)]
static CAN_BE_EMPTY: LazyLock<Vec<String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../web/src/text/can-be-empty.json"))
        .expect("can-be-empty.json is a list")
});

/// Why the whole file can't be used. Neither says what is in it.
#[derive(Debug, thiserror::Error)]
pub enum BadTextFile {
    #[error("it isn't valid JSON, line {line}, column {column}")]
    Json { line: usize, column: usize },
    #[error("it has to be one JSON object, with the names of lines and their new text")]
    NotAnObject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
enum BadLine {
    #[error("there is no line with this name")]
    Unknown,
    #[error("the new text has to be in quotes")]
    NotText,
    #[error("its words in braces differ from the original")]
    Placeholder,
    #[error("this line can't be empty")]
    Empty,
}

/// The lines that passed the check, and what was wrong with the others.
#[derive(Clone, Debug, Default)]
pub struct ReplacedText {
    lines: Arc<BTreeMap<String, String>>,
    /// A tag for the head of the page, unless nothing is replaced.
    tag: Option<Arc<str>>,
    bad: Arc<[(String, BadLine)]>,
}

impl ReplacedText {
    /// Reads an object such as `{"login.title": "Welcome"}`.
    pub fn parse(file: &str) -> Result<Self, BadTextFile> {
        // Some editors on Windows start a file with this mark.
        let file = file.trim_start_matches('\u{feff}');
        let given: Value = serde_json::from_str(file).map_err(|error| BadTextFile::Json {
            line: error.line(),
            column: error.column(),
        })?;
        let Value::Object(given) = given else {
            return Err(BadTextFile::NotAnObject);
        };
        let mut good = BTreeMap::new();
        let mut bad = Vec::new();
        for (name, line) in given {
            match check(&name, &line) {
                Ok(line) => {
                    good.insert(name, line.to_owned());
                }
                Err(why) => bad.push((name, why)),
            }
        }
        let tag = (!good.is_empty()).then(|| {
            let lines = escaped(&serde_json::json!(good).to_string());
            format!(r#"<meta name="replaced-text" content="{lines}">"#).into()
        });
        Ok(Self {
            lines: good.into(),
            tag,
            bad: bad.into(),
        })
    }

    /// Logs the lines that weren't used, by name and never with their text.
    pub fn report(&self) {
        for (name, why) in self.bad.iter() {
            // Someone can mix up the names and the text.
            let written = name.split('.').all(|step| step.chars().all(is_name));
            let name = if written { name } else { "(not a name)" };
            tracing::warn!(line = name, %why, "a replaced line isn't used");
        }
    }

    /// What the server itself writes: the titles of cards for incidents, and why it suggests
    /// something about them.
    pub(crate) fn incident_words(&self) -> IncidentWords {
        let line = |name: &str| self.line(&format!("incidents.{name}"));
        let guess = |name| {
            let of = |part| line(&format!("hypotheses.{name}.{part}"));
            GuessWords {
                title: of("title"),
                seen: of("seen"),
                settles: of("settles"),
            }
        };
        IncidentWords {
            fails: line("fails"),
            more_fail: line("moreFail"),
            slow: line("slow"),
            more_slow: line("moreSlow"),
            fewer: line("fewer"),
            more_fewer: line("moreFewer"),
            error_rate: line("errorRate"),
            average: line("average"),
            percentile: line("percentile"),
            throughput: line("throughput"),
            came_back: line("cameBack"),
            is_gone: line("isGone"),
            out_of_memory: line("outOfMemory"),
            out_of_ports: line("outOfPorts"),
            lost_remote: line("lostRemote"),
            from_log: line("fromLog"),
            hypotheses: HypothesisWords {
                gives_up: guess("givesUp"),
                no_room: guess("noRoom"),
                refuses: guess("refuses"),
                gateway: guess("gateway"),
                overloaded: guess("overloaded"),
                full: FullWords {
                    title: line("hypotheses.full.title"),
                    before: line("hypotheses.full.before"),
                    at_once: line("hypotheses.full.atOnce"),
                    settles: line("hypotheses.full.settles"),
                },
                clues: ClueWords {
                    limit: guess("limit"),
                    generator: guess("generator"),
                    file: line("hypotheses.generator.file"),
                    job: guess("job"),
                    regular_failures: guess("regularFailures"),
                    fills: guess("fills"),
                },
            },
        }
    }

    /// The sentences of a report, with those of the operator.
    pub(crate) fn report_words(&self) -> Result<ReportWords, ServiceError> {
        let mut words = ORIGINAL.clone();
        for (name, line) in self.lines.iter() {
            let mut steps = name.split('.');
            let place = steps.try_fold(&mut words, |group, step| group.get_mut(step));
            if let Some(place) = place {
                *place = Value::String(line.clone());
            }
        }
        let words = serde_json::from_value(words);
        words.map_err(|_| ServiceError::Internal("a sentence of the report is missing"))
    }

    /// The operator's line, or the original. Empty when there is none with this name.
    fn line(&self, name: &str) -> String {
        let replaced = self.lines.get(name).map(String::as_str);
        let line = replaced.or_else(|| original(name)?.as_str());
        line.unwrap_or_default().to_owned()
    }

    /// The page with the replaced lines in it, or nothing when there are none.
    pub(crate) fn put_into(&self, page: &[u8]) -> Option<String> {
        let tag = self.tag.as_ref()?;
        let page = String::from_utf8_lossy(page);
        Some(page.replacen("</head>", &format!("{tag}</head>"), 1))
    }
}

fn original(name: &str) -> Option<&'static Value> {
    name.split('.')
        .try_fold(&*ORIGINAL, |group, step| group.get(step))
}

fn check<'a>(name: &str, line: &'a Value) -> Result<&'a str, BadLine> {
    let original = original(name)
        .and_then(Value::as_str)
        .ok_or(BadLine::Unknown)?;
    let line = line.as_str().ok_or(BadLine::NotText)?;
    if line.trim().is_empty() && !CAN_BE_EMPTY.iter().any(|kept| kept == name) {
        return Err(BadLine::Empty);
    }
    if placeholders(original) != placeholders(line) {
        return Err(BadLine::Placeholder);
    }
    Ok(line)
}

/// What names and words in braces are made of.
fn is_name(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// The words in braces, which the front end fills in.
fn placeholders(line: &str) -> BTreeSet<&str> {
    line.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(word, _)| word)
        .filter(|word| !word.is_empty() && word.chars().all(is_name))
        .collect()
}

/// Safe between the quotes of an attribute.
fn escaped(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    const PAGE: &[u8] = b"<head><title>Redthread</title></head><body></body>";

    fn page(file: &str) -> Option<String> {
        ReplacedText::parse(file).unwrap().put_into(PAGE)
    }

    #[test]
    fn a_replaced_line_stands_in_the_head_of_the_page() {
        assert_eq!(
            page(r#"{"login.title": "Welcome"}"#).unwrap(),
            "<head><title>Redthread</title><meta name=\"replaced-text\" \
             content=\"{&quot;login.title&quot;:&quot;Welcome&quot;}\"></head><body></body>"
        );
        assert_eq!(page("{}"), None);
        assert!(page("\u{feff}{\"toasts\": \"News\"}").is_some());
    }

    #[test]
    fn a_bad_line_falls_back_to_the_original() {
        for (name, line, why) in [
            ("login.gone", r#""x""#, BadLine::Unknown),
            ("login", r#""x""#, BadLine::Unknown),
            ("login/title", r#""x""#, BadLine::Unknown),
            ("", r#""x""#, BadLine::Unknown),
            ("login.title.more", r#""x""#, BadLine::Unknown),
            ("login.title", "7", BadLine::NotText),
            ("login.title", "null", BadLine::NotText),
            (
                "sessions.revokeName",
                r#""Revoke {label}""#,
                BadLine::Placeholder,
            ),
            (
                "sessions.revokeName",
                r#""Revoke {label}, {lastused}""#,
                BadLine::Placeholder,
            ),
            (
                "password.hint",
                r#""At least 12 characters, {label}""#,
                BadLine::Placeholder,
            ),
            ("errors.internal", r#""""#, BadLine::Empty),
            ("sessions.revokeKeep", r#"" ""#, BadLine::Empty),
        ] {
            let file = format!(r#"{{"{name}": {line}, "login.email": "Address"}}"#);
            let text = ReplacedText::parse(&file).unwrap();
            assert_eq!(*text.bad, [(name.to_owned(), why)], "{file}");
            let page = text.put_into(PAGE).unwrap();
            assert!(page.contains("{&quot;login.email&quot;:&quot;Address&quot;}"));
        }
    }

    #[test]
    fn a_line_can_be_reworded_and_a_hint_emptied() {
        let file = r#"{
            "sessions.revokeName": "{lastUsed}: {label} { }",
            "errors.internal": "Call us",
            "password.hint": ""
        }"#;
        assert!(ReplacedText::parse(file).unwrap().bad.is_empty());
    }

    #[test]
    fn text_cannot_leave_its_attribute() {
        let file = r#"{"login.title": "\"><script>alert(1)</script></head>&quot;'"}"#;
        let page = page(file).unwrap();
        assert!(!page.contains("<script"));
        assert_eq!(page.matches("</head>").count(), 1);
        assert!(page.contains(r"\&quot;&gt;&lt;script&gt;"));
        assert!(page.contains("&amp;quot;'"));
    }

    #[test]
    fn a_file_that_is_not_json_says_where_and_not_what() {
        for (file, message) in [
            ("{\"login.title\": secret}", "line 1, column 17"),
            ("{\"login.title\": \"secret\"", "line 1, column 24"),
            ("", "line 1, column 0"),
            ("\"secret\"", "one JSON object"),
            ("[\"secret\"]", "one JSON object"),
        ] {
            let error = ReplacedText::parse(file).unwrap_err().to_string();
            assert!(error.contains(message), "{error}");
            assert!(!error.contains("secret"), "{error}");
        }
    }

    #[test]
    fn what_can_be_empty_exists() {
        for name in CAN_BE_EMPTY.iter() {
            assert!(original(name).is_some_and(Value::is_string), "{name}");
        }
    }

    #[test]
    fn the_titles_of_incidents_can_be_reworded() {
        let words = ReplacedText::default().incident_words();
        assert_eq!(words.fails, "{name} fails");
        let all = format!("{words:?}");
        assert!(!all.contains("\"\""), "a line is missing: {all}");

        let file = r#"{"incidents.fails": "{name} is broken"}"#;
        let words = ReplacedText::parse(file).unwrap().incident_words();
        assert_eq!(words.fails, "{name} is broken");
        assert_eq!(words.slow, "{name} is slow");
    }

    #[test]
    fn a_report_has_every_sentence_and_those_of_the_operator() {
        assert!(ReplacedText::default().report_words().is_ok());
        let file = r#"{"report.parts.findings": "What we found"}"#;
        let words = ReplacedText::parse(file).unwrap().report_words().unwrap();
        assert!(format!("{words:?}").contains("What we found"));
    }
}

use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The longest name of a project, campaign or run, in characters.
pub const MAX_NAME_LENGTH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a name needs 1 to {MAX_NAME_LENGTH} characters on one line")]
pub struct BadName;

/// Zero-width characters. Inside a name they have a use, in emoji for example. Around it, or
/// alone, they only make two names look the same.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}')
}

/// Line breaks, control characters, and those that show the rest of a name in reverse.
fn is_refused(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}'..='\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// The name of a project, campaign or run as it is stored: without spaces around it.
pub fn clean_name(text: &str) -> Result<&str, BadName> {
    let name = text.trim_matches(|c: char| c.is_whitespace() || is_invisible(c));
    let fits = (1..=MAX_NAME_LENGTH).contains(&name.chars().count());
    if fits && !name.chars().any(is_refused) {
        Ok(name)
    } else {
        Err(BadName)
    }
}

/// What a run was meant to measure. The baseline is what the others are compared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Baseline,
    Load,
    Stress,
    Scalability,
    Other,
}

impl RunKind {
    pub const ALL: [Self; 5] = [
        Self::Baseline,
        Self::Load,
        Self::Stress,
        Self::Scalability,
        Self::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Load => "load",
            Self::Stress => "stress",
            Self::Scalability => "scalability",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the type of a run must be baseline, load, stress, scalability or other")]
pub struct UnknownRunKind;

impl FromStr for RunKind {
    type Err = UnknownRunKind;

    fn from_str(text: &str) -> Result<Self, UnknownRunKind> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or(UnknownRunKind)
    }
}

#[cfg(test)]
mod tests {
    use super::{BadName, MAX_NAME_LENGTH, RunKind, clean_name};

    #[test]
    fn names_are_trimmed_and_limited() {
        assert_eq!(clean_name("  Checkout Q3 \n"), Ok("Checkout Q3"));
        let longest = "é".repeat(MAX_NAME_LENGTH);
        assert_eq!(clean_name(&longest), Ok(longest.as_str()));
        assert_eq!(clean_name("\u{200b}Checkout\u{a0}"), Ok("Checkout"));
        let family = "\u{1f468}\u{200d}\u{1f469}";
        assert_eq!(clean_name(family), Ok(family));
        for wrong in [
            "",
            " \t ",
            "\u{200b} \u{feff}",
            "two\nlines",
            "two\u{2028}lines",
            "a\0b",
            "pay\u{202e}gnp.exe",
            &"x".repeat(201),
        ] {
            assert_eq!(clean_name(wrong), Err(BadName), "{wrong:?}");
        }
    }

    #[test]
    fn run_kinds_read_back_as_written() {
        for kind in RunKind::ALL {
            assert_eq!(kind.as_str().parse(), Ok(kind));
        }
        assert!("soak".parse::<RunKind>().is_err());
    }
}

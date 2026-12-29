//! Which variables a text reads and sets when JMeter fills it in.

use std::collections::BTreeMap;
use std::sync::Arc;

use redthread_ingest::jmx::REMOVED;
use sha2::{Digest, Sha256};

use crate::answers::Answers;
use crate::code;
use crate::names::{Piece, pieces};
use crate::uses::{Gives, Read, Set};
use crate::variables::arguments;

/// Functions inside functions.
const DEPTH: usize = 20;
/// Of a script's text, in bytes. A gap is for reading, and nobody reads more than this.
const MOST_EXCERPT: usize = 64 * 1024;

/// What a text or an element does with variables.
#[derive(Debug, Clone, Default)]
pub(crate) struct Parts {
    /// By variable.
    reads: BTreeMap<String, Kind>,
    pub sets: Vec<Set>,
    pub gaps: Vec<Gap>,
}

#[derive(Debug, Clone, Copy)]
struct Kind {
    guessed: bool,
    certain: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Gap {
    Code {
        hash: String,
        excerpt: String,
    },
    /// A script in a file of its own, which nobody gave us.
    File(String),
    /// A variable is set, but only the test knew its name.
    Name,
}

impl Parts {
    /// The code of a whole script.
    pub(crate) fn of_code(code: &str, language: &str) -> Self {
        let mut parts = Self::default();
        parts.code(code, language, DEPTH);
        parts
    }

    /// Puts what someone said in the place of each gap it is about. `own` is whether the scripts
    /// run with the request.
    pub(crate) fn settle(&mut self, answers: &Answers, own: bool) {
        for gap in std::mem::take(&mut self.gaps) {
            let answer = match &gap {
                Gap::Code { hash, .. } => answers.get(hash),
                Gap::File(_) | Gap::Name => None,
            };
            let Some(answer) = answer else {
                self.gaps.push(gap);
                continue;
            };
            for name in &answer.reads {
                let kind = Kind {
                    guessed: true,
                    certain: true,
                };
                self.read(name, kind);
            }
            let from: Arc<[String]> = answer.reads.clone().into();
            self.sets.extend(answer.sets.iter().map(|name| Set {
                variable: name.clone(),
                gives: Gives::Itself,
                own,
                from: Arc::clone(&from),
                keeps: false,
                guessed: true,
            }));
        }
    }

    pub(crate) fn text(&mut self, text: &str) {
        self.fill(text, DEPTH, true);
    }

    pub(crate) fn add(&mut self, other: &Self) {
        self.add_reads(other);
        self.sets.extend_from_slice(&other.sets);
        self.gaps.extend_from_slice(&other.gaps);
    }

    pub(crate) fn add_reads(&mut self, other: &Self) {
        for (name, kind) in &other.reads {
            self.read(name, *kind);
        }
    }

    pub(crate) fn forget_reads(&mut self) {
        self.reads.clear();
    }

    pub(crate) fn names(&self) -> Arc<[String]> {
        self.reads.keys().cloned().collect()
    }

    pub(crate) fn into_reads(self) -> Vec<Read> {
        let read = |(variable, kind): (String, Kind)| Read {
            variable,
            guessed: kind.guessed,
            certain: kind.certain,
        };
        self.reads.into_iter().map(read).collect()
    }

    fn read(&mut self, name: &str, kind: Kind) {
        // JMeter sets these itself.
        let own = ["JMeterThread.", "START.", "TESTSTART."];
        if name.is_empty()
            || name.contains(REMOVED)
            || own.iter().any(|start| name.starts_with(start))
        {
            return;
        }
        if let Some(known) = self.reads.get_mut(name) {
            known.guessed &= kind.guessed;
            known.certain |= kind.certain;
        } else {
            self.reads.insert(name.to_owned(), kind);
        }
    }

    fn fill(&mut self, text: &str, depth: usize, certain: bool) {
        let Some(depth) = depth.checked_sub(1) else {
            return;
        };
        let kind = Kind {
            guessed: false,
            certain,
        };
        for piece in pieces(text) {
            let Piece::Reference(inside) = piece else {
                continue;
            };
            if let Some(call) = inside.strip_prefix("__") {
                self.call(call, depth, certain);
            } else if certain || inside.chars().all(|one| !"()\"' +${}".contains(one)) {
                self.read(inside, kind);
            } else {
                // Groovy's own `${...}`.
                self.fill(inside, depth, certain);
            }
        }
    }

    /// A function: `P(threads,10)`.
    fn call(&mut self, call: &str, depth: usize, certain: bool) {
        let kind = Kind {
            guessed: false,
            certain: true,
        };
        let (function, rest) = call.split_once('(').unwrap_or((call, ""));
        let arguments = arguments(rest.strip_suffix(')').unwrap_or(rest));
        let first = arguments.first().copied().unwrap_or_default();
        let mut own = Self::default();
        let is_code = matches!(
            function,
            "groovy" | "BeanShell" | "javaScript" | "jexl2" | "jexl3"
        );
        match function {
            _ if is_code => own.code(&without_escapes(first), function, depth),
            "V" => own.read(&any_number(first), kind),
            "evalVar" => own.read(first, kind),
            "RandomFromMultipleVars" => {
                for name in first.split('|') {
                    own.read(name.trim(), kind);
                }
            }
            _ => {}
        }
        for argument in arguments.iter().skip(usize::from(is_code)) {
            own.fill(argument, depth, certain);
        }
        if let Some(name) = stored(function, &arguments) {
            own.sets.push(Set {
                variable: name.to_owned(),
                gives: if function == "split" {
                    Gives::List
                } else {
                    Gives::Itself
                },
                own: false,
                from: own.names(),
                keeps: false,
                guessed: is_code,
            });
        }
        // Functions are filled in before there is an answer.
        for set in &mut own.sets {
            set.own = false;
        }
        self.add(&own);
    }

    fn code(&mut self, code: &str, language: &str, depth: usize) {
        let found = code::read(code, language);
        let mut own = Self::default();
        // JMeter fills in the code too, before it runs. What it doesn't know, it leaves to the
        // script, where `${name}` can be a variable of its own.
        own.fill(code, depth, false);
        for name in &found.gets {
            let kind = Kind {
                guessed: true,
                certain: true,
            };
            own.read(name, kind);
        }
        let from = own.names();
        for put in found.puts {
            own.sets.push(Set {
                variable: put.name,
                gives: Gives::Itself,
                own: true,
                from: if put.constant {
                    Arc::default()
                } else {
                    Arc::clone(&from)
                },
                keeps: !put.always,
                guessed: true,
            });
        }
        if found.gap {
            own.gaps.push(Gap::Code {
                hash: hash(code),
                excerpt: code[..code.floor_char_boundary(MOST_EXCERPT)].to_owned(),
            });
        }
        self.add(&own);
    }
}

/// The variable that a function keeps its result in, when it is asked to.
fn stored<'a>(function: &str, arguments: &[&'a str]) -> Option<&'a str> {
    let position = match function {
        "machineIP" | "machineName" | "samplerName" => 0,
        "BeanShell"
        | "RandomFromMultipleVars"
        | "StringFromFile"
        | "counter"
        | "escapeOroRegexpChars"
        | "groovy"
        | "javaScript"
        | "jexl2"
        | "jexl3"
        | "property"
        | "split"
        | "time" => 1,
        "FileToString" | "Random" | "RandomString" | "changeCase" => 2,
        "dateTimeConvert" => 3,
        "RandomDate" | "digest" | "timeShift" => 4,
        // The last one, after two numbers or more.
        "intSum" | "longSum" if arguments.len() > 2 => arguments.len() - 1,
        _ => return None,
    };
    let name = arguments.get(position)?;
    let number = function.ends_with("Sum") && name.parse::<i64>().is_ok();
    (!name.is_empty() && !name.contains("${") && !number).then_some(*name)
}

/// `ids_${n}` is one of a list, so its first one stands for all.
fn any_number(name: &str) -> String {
    let one = |piece| match piece {
        Piece::Text(text) => text,
        Piece::Reference(_) => "1".into(),
    };
    pieces(name).into_iter().map(one).collect()
}

/// In a function, a backslash keeps a comma from ending the argument.
fn without_escapes(argument: &str) -> String {
    let mut plain = String::with_capacity(argument.len());
    let mut letters = argument.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '\\'
            && let Some(next) = letters.next_if(|next| matches!(next, ',' | '\\'))
        {
            plain.push(next);
        } else {
            plain.push(letter);
        }
    }
    plain
}

pub(crate) fn hash(text: &str) -> String {
    let mut shown = String::with_capacity(64);
    for byte in Sha256::digest(text) {
        for half in [byte >> 4, byte & 15] {
            shown.push(char::from_digit(half.into(), 16).unwrap_or('0'));
        }
    }
    shown
}

//! Reads a log of JMeter: what it warned about, and what went wrong with the load generator
//! itself.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, Read, Seek};

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::jmx::clean_text;
use crate::{Error, Limits, input};

/// What is looked at of one line. The rest is skipped.
const LINE: usize = 4_096;
/// How much of a message is kept, in characters.
const SHOWN: usize = 300;
/// How many different messages are told apart, and how many of them are returned.
const KNOWN_GROUPS: usize = 1_000;
const MOST_GROUPS: usize = 20;
/// What stands in the place of a word that isn't shown.
const GONE: &str = "…";
/// The word after one of these is a name when it is another one in so many messages.
const BEFORE_NAMES: [&str; 4] = ["for", "user", "username", "account"];
const NAMES: usize = 3;

#[derive(Debug, Clone)]
pub struct Settings {
    /// The times in a log never have a timezone. Without this one, they are read as UTC.
    pub zone: Option<TimeZone>,
    pub limits: Limits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Warning,
    Error,
}

/// What can go wrong with the machine that makes the load. The numbers of the run can then be wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProblemKind {
    OutOfMemory,
    /// No free network ports or open files are left.
    OutOfPorts,
    LostRemote,
}

/// When something was written, and how often.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub count: u64,
    pub first: Timestamp,
    pub last: Timestamp,
    /// Of the first one, from 1.
    pub line: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub seen: Seen,
}

/// Messages that only differ in their numbers, or in the name of a user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub level: Level,
    /// Without credentials, and with "…" for each word that wasn't the same in all of them.
    pub text: String,
    pub seen: Seen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// What was written, with a time and a level. One can have several lines.
    pub entries: u64,
    pub first: Timestamp,
    pub last: Timestamp,
    /// The first one that happened comes first.
    pub problems: Vec<Problem>,
    /// The most frequent first.
    pub groups: Vec<Group>,
    /// How many more warnings and errors there are, outside of `groups`.
    pub others: u64,
    pub zone_guessed: bool,
}

/// One line as it is written, for a drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub number: u64,
    /// Of this line, or of the last one before it that has a time.
    pub at: Option<Timestamp>,
    /// Without the time and without credentials.
    pub text: String,
}

/// The start of an entry: `2026-03-02 14:31:07,412 WARN o.a.j.e.StandardJMeterEngine: ...`.
struct Head<'a> {
    at: DateTime,
    /// `None` for what is only said.
    level: Option<Level>,
    text: &'a str,
}

fn number(text: &str) -> Option<i16> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// The time at the start of a line, and what comes after it.
fn time(line: &str) -> Option<(DateTime, &str)> {
    let (day, clock) = (line.get(..10)?, line.get(11..19)?);
    let separator = |at: usize| line.as_bytes().get(at).copied();
    let is_date = matches!(
        (separator(4), separator(7)),
        (Some(b'-'), Some(b'-')) | (Some(b'/'), Some(b'/'))
    );
    let is_clock = matches!(separator(10), Some(b' ' | b'T'))
        && separator(13) == Some(b':')
        && separator(16) == Some(b':');
    if !is_date || !is_clock {
        return None;
    }
    let part = |text: &str, from: usize| number(text.get(from..from + 2)?)?.try_into().ok();
    let mut rest = &line[19..];
    let mut nanos = 0;
    if let Some(after) = rest.strip_prefix([',', '.']) {
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        nanos = format!("{:0<9.9}", &after[..digits]).parse().ok()?;
        rest = &after[digits..];
    }
    let at = DateTime::new(
        number(day.get(..4)?)?,
        part(day, 5)?,
        part(day, 8)?,
        part(clock, 0)?,
        part(clock, 3)?,
        part(clock, 6)?,
        nanos,
    );
    Some((at.ok()?, rest))
}

fn head(line: &str) -> Option<Head<'_>> {
    let (at, mut rest) = time(line)?;
    // Some set-ups write the thread before the level.
    for _ in 0..3 {
        rest = rest.trim_start();
        let (word, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let level = match word.trim_matches(['[', ']', ':']) {
            "TRACE" | "DEBUG" | "INFO" => None,
            "WARN" | "WARNING" => Some(Level::Warning),
            "ERROR" | "FATAL" => Some(Level::Error),
            _ => {
                rest = after;
                continue;
            }
        };
        let text = after.trim_start().trim_start_matches("- ");
        return Some(Head { at, level, text });
    }
    None
}

/// Also in what Java prints without a time. `HeapDumpOnOutOfMemoryError` is only a setting.
fn is_out_of_memory(line: &str) -> bool {
    line.match_indices("OutOfMemoryError").any(|(at, _)| {
        let before = line[..at].chars().next_back();
        !before.is_some_and(char::is_alphanumeric)
    })
}

const PORTS: [&str; 5] = [
    "java.net.BindException",
    "Address already in use",
    "Cannot assign requested address",
    "Can't assign requested address",
    "Too many open files",
];
const REMOTE: [&str; 3] = ["java.rmi.", "over RMI", "remote engines could not be"];

/// Only in a warning or an error, with the lines that belong to it.
fn problem_in(line: &str, is_wrong: bool) -> Option<ProblemKind> {
    let has = |words: &[&str]| is_wrong && words.iter().any(|word| line.contains(word));
    if is_out_of_memory(line) {
        Some(ProblemKind::OutOfMemory)
    } else if has(&PORTS) {
        Some(ProblemKind::OutOfPorts)
    } else {
        has(&REMOTE).then_some(ProblemKind::LostRemote)
    }
}

/// The text with a 0 in the place of each number, and of each address of an object, such as `@1f4a`.
fn without_numbers(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(one) = rest.next() {
        if one == '@' {
            plain.push(one);
            while rest.next_if(char::is_ascii_hexdigit).is_some() {}
        } else if one.is_ascii_digit() {
            plain.push('0');
            while rest
                .next_if(|next| next.is_ascii_digit() || matches!(next, '.' | ','))
                .is_some()
            {}
        } else {
            plain.push(one);
        }
    }
    plain
}

fn shown(text: &str) -> String {
    cut(clean_text(text.trim_end()))
}

fn cut(text: String) -> String {
    match text.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// The text without the addresses of people.
fn without_addresses(text: &str) -> String {
    let is_address = |word: &str| {
        word.split_once('@').is_some_and(|(name, host)| {
            !name.is_empty() && !word.contains('/') && host.trim_end_matches('.').contains('.')
        })
    };
    let words = text
        .split(' ')
        .map(|word| if is_address(word) { GONE } else { word });
    words.collect::<Vec<_>>().join(" ")
}

/// What two messages with as many words have in common.
fn common(one: &str, other: &str) -> String {
    let words = one.split(' ').zip(other.split(' '));
    let words = words.map(|(a, b)| if a == b { a } else { GONE });
    words.collect::<Vec<_>>().join(" ")
}

/// Puts messages together that are the same but for the name of a user.
fn without_names(groups: HashMap<(Level, String), Group>) -> Vec<Group> {
    let mut names: BTreeMap<(Level, String), BTreeSet<&str>> = BTreeMap::new();
    for (level, key) in groups.keys() {
        for (name, rest) in names_in(key) {
            names.entry((*level, rest)).or_default().insert(name);
        }
    }
    names.retain(|_, names| names.len() >= NAMES);
    let mut merged: BTreeMap<(Level, String), Group> = BTreeMap::new();
    for ((level, key), group) in &groups {
        let mut rests = names_in(key).map(|(_, rest)| (*level, rest));
        let place = rests.find(|rest| names.contains_key(rest));
        let place = place.unwrap_or_else(|| (*level, key.clone()));
        let Some(known) = merged.get_mut(&place) else {
            merged.insert(place, group.clone());
            continue;
        };
        known.text = common(&known.text, &group.text);
        let (seen, more) = (&mut known.seen, &group.seen);
        seen.count += more.count;
        seen.first = seen.first.min(more.first);
        seen.last = seen.last.max(more.last);
        seen.line = seen.line.min(more.line);
    }
    merged.into_values().collect()
}

/// Each word that can be a name, with the message without it.
fn names_in(message: &str) -> impl Iterator<Item = (&str, String)> {
    let words: Vec<&str> = message.split(' ').collect();
    let is_before = |word: &str| {
        let word = word.trim_end_matches(':');
        BEFORE_NAMES
            .iter()
            .any(|one| word.eq_ignore_ascii_case(one))
    };
    let places: Vec<usize> = (1..words.len())
        .filter(|at| is_before(words[at - 1]))
        .collect();
    places.into_iter().map(move |at| {
        let mut rest = words.clone();
        rest[at] = GONE;
        (words[at], rest.join(" "))
    })
}

/// Goes through the lines, with their number from 1. Stops when `each` says false.
fn each_line(
    mut reader: impl BufRead,
    mut each: impl FnMut(u64, &str) -> bool,
) -> Result<(), Error> {
    let mut line = Vec::with_capacity(LINE);
    let mut number = 0;
    loop {
        line.clear();
        let mut is_there = false;
        loop {
            let part = match reader.fill_buf() {
                Ok(part) => part,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            };
            if part.is_empty() {
                break;
            }
            is_there = true;
            let end = part.iter().position(|byte| *byte == b'\n');
            let whole = end.unwrap_or(part.len());
            let room = LINE.saturating_sub(line.len()).min(whole);
            line.extend_from_slice(&part[..room]);
            let used = end.map_or(whole, |end| end + 1);
            reader.consume(used);
            if end.is_some() {
                break;
            }
        }
        if !is_there {
            return Ok(());
        }
        number += 1;
        if !each(number, String::from_utf8_lossy(&line).trim_end()) {
            return Ok(());
        }
    }
}

fn add(seen: Option<&mut Seen>, at: Timestamp, line: u64) -> Option<Seen> {
    let Some(seen) = seen else {
        return Some(Seen {
            count: 1,
            first: at,
            last: at,
            line,
        });
    };
    seen.count += 1;
    seen.first = seen.first.min(at);
    seen.last = seen.last.max(at);
    None
}

struct Reader {
    zone: TimeZone,
    entries: u64,
    /// Of the first and the last entry, and of the one that a line without a time belongs to.
    span: Option<(Timestamp, Timestamp)>,
    now: Option<Timestamp>,
    is_wrong: bool,
    /// Found in this entry already.
    found: Vec<ProblemKind>,
    problems: Vec<Problem>,
    groups: HashMap<(Level, String), Group>,
    others: u64,
}

impl Reader {
    fn line(&mut self, number: u64, line: &str) {
        if let Some(head) = head(line)
            && let Ok(at) = self.zone.to_timestamp(head.at)
        {
            self.entries += 1;
            let (first, last) = self.span.unwrap_or((at, at));
            self.span = Some((first.min(at), last.max(at)));
            self.now = Some(at);
            self.is_wrong = head.level.is_some();
            self.found.clear();
            if let Some(level) = head.level {
                self.group(level, head.text, at, number);
            }
        }
        let Some(at) = self.now else { return };
        let Some(kind) = problem_in(line, self.is_wrong) else {
            return;
        };
        if self.found.contains(&kind) {
            return;
        }
        self.found.push(kind);
        let known = self.problems.iter_mut().find(|known| known.kind == kind);
        if let Some(seen) = add(known.map(|known| &mut known.seen), at, number) {
            self.problems.push(Problem { kind, seen });
        }
    }

    fn group(&mut self, level: Level, text: &str, at: Timestamp, line: u64) {
        let text = without_addresses(&clean_text(text.trim_end()));
        let key = (level, without_numbers(&text));
        let is_full = self.groups.len() >= KNOWN_GROUPS;
        let known = self.groups.get_mut(&key);
        if known.is_none() && is_full {
            self.others += 1;
            return;
        }
        if let Some(seen) = add(
            known.map(|known| {
                if known.text != text {
                    known.text = common(&known.text, &text);
                }
                &mut known.seen
            }),
            at,
            line,
        ) {
            self.groups.insert(key, Group { level, text, seen });
        }
    }
}

/// Reads the whole log.
pub fn read(input: impl Read + Seek, settings: &Settings) -> Result<Summary, Error> {
    let mut reader = Reader {
        zone: settings.zone.clone().unwrap_or(TimeZone::UTC),
        entries: 0,
        span: None,
        now: None,
        is_wrong: false,
        found: Vec::new(),
        problems: Vec::new(),
        groups: HashMap::new(),
        others: 0,
    };
    input::open(input, &settings.limits, |text| {
        each_line(text.reader, |number, line| {
            reader.line(number, line);
            true
        })
    })?;
    let (first, last) = reader.span.ok_or(Error::NotALog)?;
    let mut problems = reader.problems;
    problems.sort_by_key(|problem| (problem.seen.first, problem.seen.line));
    let mut groups = without_names(reader.groups);
    groups.sort_by_key(|group| (std::cmp::Reverse(group.seen.count), group.seen.line));
    let rest = groups.split_off(groups.len().min(MOST_GROUPS));
    // Not before: names of different lengths would cut the same message in different places.
    for group in &mut groups {
        group.text = cut(std::mem::take(&mut group.text));
    }
    Ok(Summary {
        entries: reader.entries,
        first,
        last,
        problems,
        groups,
        others: reader.others + rest.iter().map(|group| group.seen.count).sum::<u64>(),
        zone_guessed: settings.zone.is_none(),
    })
}

/// The lines from one number to another, both included.
pub fn lines(
    input: impl Read + Seek,
    settings: &Settings,
    from: u64,
    to: u64,
) -> Result<Vec<Line>, Error> {
    let zone = settings.zone.clone().unwrap_or(TimeZone::UTC);
    let mut now = None;
    let mut found = Vec::new();
    input::open(input, &settings.limits, |text| {
        each_line(text.reader, |number, line| {
            let start = time(line);
            if let Some((at, _)) = start {
                now = zone.to_timestamp(at).ok();
            }
            if number >= from && number <= to {
                found.push(Line {
                    number,
                    at: now,
                    text: shown(start.map_or(line, |(_, rest)| rest.trim_start())),
                });
            }
            number < to
        })
    })?;
    Ok(found)
}

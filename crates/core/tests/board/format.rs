//! Stored boards stay readable for ever: `tests/format/` is never edited, only added to.

use std::collections::BTreeSet;

use redthread_core::*;

use crate::who::all_names;

/// One record of each op, then the board they give.
const V1: &str = include_str!("../format/v1.jsonl");
/// The same with the link `needs`.
const V2: &str = include_str!("../format/v2.jsonl");
/// The same with every field of a symptom.
const V3: &str = include_str!("../format/v3.jsonl");

fn names_in(value: &serde_json::Value, found: &mut BTreeSet<String>) {
    for part in value.as_array().unwrap() {
        found.insert(part["type"].as_str().unwrap().to_owned());
    }
}

#[test]
fn every_format_still_reads() {
    for (format, file) in [(1, V1), (2, V2), (3, V3)] {
        reads(format, file);
    }
}

fn reads(format: u32, file: &str) {
    let (records, last) = file.trim_end().rsplit_once('\n').unwrap();
    let written = format!("{{\"format\":{format},");
    let current = format!("{{\"format\":{FORMAT},");
    let mut board = Board::default();
    let mut ops = BTreeSet::new();
    let mut parts = BTreeSet::new();
    for line in records.lines() {
        let record = read_record(line).unwrap();
        // Reading and writing keeps every field, and brings the record to the current format.
        assert!(line.starts_with(&written));
        let line = line.replacen(&written, &current, 1);
        assert_eq!(write_record(&record).unwrap(), line);
        board = apply(&board, &record).unwrap();
        ops.insert(record.op.name().to_owned());
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        names_in(&value["before"], &mut parts);
    }
    assert_eq!(serde_json::to_string(&board).unwrap(), last);
    assert_eq!(serde_json::from_str::<Board>(last).unwrap(), board);
    // A new op needs a new format, and a file with its record.
    assert_eq!(ops, all_names().into_iter().collect());
    assert_eq!(parts, names_of::<Part>(TAGGED).into_iter().collect());
}

const TAGGED: &str = r#"{"type":"?"}"#;
const PLAIN: &str = r#""?""#;

/// Every name a type can have, as `serde` lists them when it meets one it doesn't know.
fn names_of<T: serde::de::DeserializeOwned>(unknown: &str) -> Vec<String> {
    let error = serde_json::from_str::<T>(unknown).err().unwrap();
    let error = error.to_string();
    let names: Vec<_> = (error.split('`').skip(3).step_by(2))
        .map(str::to_owned)
        .collect();
    assert!(names.len() > 1, "{error}");
    names
}

/// A name that isn't in the file could be renamed without the test above noticing. It looks for the
/// word only, so give a new name its own record even when another type uses the same word.
#[test]
fn every_stored_name_is_in_the_file() {
    for names in [
        names_of::<Actor>(TAGGED),
        names_of::<Amount>(TAGGED),
        names_of::<BatchKind>(TAGGED),
        names_of::<CardRole>(PLAIN),
        names_of::<DrawingKind>(PLAIN),
        names_of::<EvidenceContent>(TAGGED),
        names_of::<Field>(PLAIN),
        names_of::<Filled>(TAGGED),
        names_of::<FixStatus>(PLAIN),
        names_of::<HypothesisStatus>(TAGGED),
        names_of::<ItemId>(TAGGED),
        names_of::<Level>(PLAIN),
        names_of::<LinkKind>(PLAIN),
        names_of::<NodeKind>(TAGGED),
        names_of::<PhaseKind>(PLAIN),
        names_of::<ProposalStatus>(PLAIN),
        names_of::<ReportVersion>(PLAIN),
        names_of::<Section>(TAGGED),
        names_of::<Side>(PLAIN),
        names_of::<Source>(TAGGED),
        names_of::<TimeSource>(PLAIN),
        names_of::<Verdict>(TAGGED),
        names_of::<Visibility<String>>(r#"{"level":"?"}"#),
    ] {
        for name in names {
            assert!(V3.contains(&format!("\"{name}\"")), "{name}");
        }
    }
}

#[test]
fn a_newer_format_is_refused_by_name() {
    let line = V3.lines().next().unwrap();
    let newer = line.replacen("\"format\":3", "\"format\":4", 1);
    assert_ne!(newer, line);
    assert!(matches!(read_record(&newer), Err(ReadError::Newer(4))));
    // Even when nothing else about it is known.
    let unknown = r#"{"format":5,"op":{"type":"something_new"}}"#;
    let error = read_record(unknown).unwrap_err();
    assert!(error.to_string().contains("format 5"), "{error}");
    let broken = read_record(r#"{"op":{}}"#);
    assert!(matches!(broken, Err(ReadError::Unreadable(_))));
}

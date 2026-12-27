//! Stored boards stay readable for ever: `tests/format/` is never edited, only added to.

use std::collections::BTreeSet;

use redthread_core::*;

use crate::who::all_names;

/// One record of each op, then the board they give.
const V1: &str = include_str!("../format/v1.jsonl");

fn names_in(value: &serde_json::Value, found: &mut BTreeSet<String>) {
    for part in value.as_array().unwrap() {
        found.insert(part["type"].as_str().unwrap().to_owned());
    }
}

#[test]
fn the_first_format_still_reads() {
    let (records, last) = V1.trim_end().rsplit_once('\n').unwrap();
    let mut board = Board::default();
    let mut ops = BTreeSet::new();
    let mut parts = BTreeSet::new();
    for line in records.lines() {
        let record = read_record(line).unwrap();
        // Reading and writing keeps every field.
        assert_eq!(write_record(&record).unwrap(), line);
        board = apply(&board, &record).unwrap();
        ops.insert(record.op.name().to_owned());
        let value: serde_json::Value = serde_json::from_str(line).unwrap();
        names_in(&value["before"], &mut parts);
    }
    assert_eq!(serde_json::to_string(&board).unwrap(), last);
    assert_eq!(serde_json::from_str::<Board>(last).unwrap(), board);
    // A new op needs a new format, and a file with its record.
    assert_eq!(ops, all_names().into_iter().collect());
    let error = serde_json::from_str::<Part>(r#"{"type":"?"}"#).unwrap_err();
    let error = error.to_string();
    let all = error.split('`').skip(3).step_by(2).map(str::to_owned);
    assert_eq!(parts, all.collect());
}

#[test]
fn a_newer_format_is_refused_by_name() {
    let line = V1.lines().next().unwrap();
    let newer = line.replacen("\"format\":1", "\"format\":2", 1);
    assert_ne!(newer, line);
    assert!(matches!(read_record(&newer), Err(ReadError::Newer(2))));
    // Even when nothing else about it is known.
    let unknown = r#"{"format":3,"op":{"type":"something_new"}}"#;
    let error = read_record(unknown).unwrap_err();
    assert!(error.to_string().contains("format 3"), "{error}");
    let broken = read_record(r#"{"op":{}}"#);
    assert!(matches!(broken, Err(ReadError::Unreadable(_))));
}

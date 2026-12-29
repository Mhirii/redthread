//! Stored boards stay readable for ever: `tests/format/` is never edited, only added to.

use std::collections::BTreeSet;

use redthread_core::*;

use crate::help::*;
use crate::who::all_names;

/// One record of each op, then the board they give.
const V1: &str = include_str!("../format/v1.jsonl");
/// The same with the link `needs`.
const V2: &str = include_str!("../format/v2.jsonl");
/// The same with every field of a symptom.
const V3: &str = include_str!("../format/v3.jsonl");
/// The same with what the board keeps about an AI.
const V4: &str = include_str!("../format/v4.jsonl");
/// The same with the fixed sentence of a paragraph, and the name of a scenario.
const V5: &str = include_str!("../format/v5.jsonl");
/// The same with the error codes of a symptom.
const V6: &str = include_str!("../format/v6.jsonl");

fn names_in(value: &serde_json::Value, found: &mut BTreeSet<String>) {
    for part in value.as_array().unwrap() {
        found.insert(part["type"].as_str().unwrap().to_owned());
    }
}

#[test]
fn every_format_still_reads() {
    for (format, file) in [(1, V1), (2, V2), (3, V3), (4, V4), (5, V5), (6, V6)] {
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
    let mut known: BTreeSet<String> = all_names().into_iter().collect();
    if format < 4 {
        for new in ["withdraw_proposal", "explain_no"] {
            assert!(known.remove(new));
        }
    }
    assert_eq!(ops, known);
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
        names_of::<Confidence>(PLAIN),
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
            assert!(V6.contains(&format!("\"{name}\"")), "{name}");
        }
    }
}

#[test]
fn a_newer_format_is_refused_by_name() {
    let line = V6.lines().next().unwrap();
    let newer = line.replacen("\"format\":6", "\"format\":7", 1);
    assert_ne!(newer, line);
    assert!(matches!(read_record(&newer), Err(ReadError::Newer(7))));
    // Even when nothing else about it is known.
    let unknown = r#"{"format":8,"op":{"type":"something_new"}}"#;
    let error = read_record(unknown).unwrap_err();
    assert!(error.to_string().contains("format 8"), "{error}");
    let broken = read_record(r#"{"op":{}}"#);
    assert!(matches!(broken, Err(ReadError::Unreadable(_))));
}

/// Before format 5 it was the ID of a part of the script.
#[test]
fn an_old_scenario_is_read_as_text() {
    let line = V4.lines().find(|line| line.contains(r#""scenario":""#));
    let record = read_record(line.unwrap()).unwrap();
    let Op::WriteParagraph { section, fixed, .. } = record.op else {
        panic!("not a paragraph")
    };
    let id = "00000000-0000-0000-0000-000000000005".to_owned();
    let results = Section::Results {
        run: RunId(1),
        scenario: Some(id),
    };
    assert_eq!((section, fixed), (results, None));
}

/// Records from before format 4 say nothing about time, phases and names.
#[test]
fn older_findings_leave_the_rest_of_a_symptom_alone() {
    let mut campaign = Campaign::default();
    let start = vec![add_problem(1), add(2, full_symptom(1, "Login"))];
    campaign.try_do(&person(ANA), start).unwrap();
    let was = campaign.board.nodes()[&NodeId(2)].content.kind.clone();
    let line = r#"{"format":3,"campaign":"00000000-0000-0000-0000-000000000009","seq":3,"at":1,"actor":{"type":"algorithm","name":"detection","version":"1","started_by":null},"batch":"00000000-0000-0000-0000-000000000007","batch_kind":{"type":"change"},"from_proposal":null,"op":{"type":"set_findings","id":"00000000-0000-0000-0000-000000000002","measured":null,"consequences":[]},"before":[]}"#;
    let board = apply(&campaign.board, &read_record(line).unwrap()).unwrap();
    let mut expected = was;
    if let NodeKind::Symptom {
        measured,
        consequences,
        ..
    } = &mut expected
    {
        *measured = None;
        consequences.clear();
    }
    assert_eq!(board.nodes()[&NodeId(2)].content.kind, expected);
}

#[test]
fn findings_bring_everything_but_a_time_that_a_person_set() {
    let NodeKind::Symptom {
        measured,
        consequences,
        time: found,
        phases,
        affected,
        ..
    } = full_symptom(1, "Login")
    else {
        panic!("not a symptom")
    };
    let findings = Op::SetFindings {
        id: NodeId(2),
        measured,
        consequences,
        time: found,
        phases: Some(phases),
        affected: Some(affected),
    };
    let by_hand = Some(ObservedTime {
        window: window(5, 9),
        source: TimeSource::Human,
        whole_test: false,
    });
    for (set, kept) in [(None, found), (by_hand, by_hand)] {
        let mut campaign = Campaign::default();
        // How it failed is written once, with the card.
        let mut card = symptom(1);
        if let (
            NodeKind::Symptom { codes, cut_off, .. },
            NodeKind::Symptom {
                codes: all,
                cut_off: after,
                ..
            },
        ) = (&mut card, full_symptom(1, "Login"))
        {
            (*codes, *cut_off) = (all, after);
        }
        let start = vec![add_problem(1), add(2, card)];
        campaign.try_do(&algorithm(None), start).unwrap();
        if set.is_some() {
            let op = Op::SetTime {
                id: NodeId(2),
                time: set,
            };
            campaign.try_do(&person(ANA), vec![op]).unwrap();
        }
        campaign
            .try_do(&algorithm(None), vec![findings.clone()])
            .unwrap();
        let mut expected = full_symptom(1, "Login");
        if let NodeKind::Symptom { time, .. } = &mut expected {
            *time = kept;
        }
        assert_eq!(campaign.board.nodes()[&NodeId(2)].content.kind, expected);
        // One that a person set stays also when a person accepts another.
        let base = campaign.board.seq();
        let again = vec![propose(1, base, vec![findings.clone()])];
        campaign.try_do(&algorithm(None), again).unwrap();
        campaign.accept(&person(BEN), &[1]).unwrap();
        assert_eq!(campaign.board.nodes()[&NodeId(2)].content.kind, expected);
    }
}

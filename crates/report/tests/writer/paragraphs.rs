//! The report as paragraphs of the board: what an update writes, and what it leaves alone.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::ReportVersion::{Client, Internal};
use redthread_core::*;
use redthread_report::{ReportRun, as_stored, markdown, paragraph_ids};

use crate::help::*;

/// Updates one version, and gives the texts it wrote.
fn update(
    desk: &mut Desk,
    version: ReportVersion,
    threads: &[(u128, u128, u32)],
    runs: &[ReportRun],
) -> Vec<String> {
    let written = report(&desk.sight(version, threads), runs, Some(&limits()));
    let ops = desk.update(&written, version);
    ops.into_iter()
        .map(|op| match op {
            Op::WriteParagraph { text, .. } => text,
            other => panic!("{other:?}"),
        })
        .collect()
}

fn with_text<'a>(board: &'a Board, text: &str) -> &'a Paragraph {
    let mut found = board.paragraphs().values().filter(|it| it.text == text);
    let first = found.next().unwrap_or_else(|| panic!("no {text:?}"));
    assert!(found.next().is_none(), "{text:?} twice");
    first
}

/// As a person or an agent words a paragraph, which comes with the report page.
fn reword(paragraph: &Paragraph, text: &str) -> Op {
    Op::WriteParagraph {
        id: paragraph.id,
        base_seq: paragraph.written_from,
        version: paragraph.version,
        section: paragraph.section.clone(),
        order: paragraph.order,
        text: text.to_owned(),
        fixed: paragraph.fixed.clone(),
        rests_on: paragraph.rests_on.clone(),
    }
}

const POOL: &str = "Every login waits for a connection, and gives up after 5 s.";

fn body(id: u128, text: &str) -> Op {
    Op::EditNode {
        id: NodeId(id),
        title: None,
        body: Some(text.to_owned()),
    }
}

#[test]
fn every_sentence_has_an_id_of_its_own_in_each_version() {
    let desk = login_cascade();
    let written = report(&desk.sight(Internal, &CHAIN), &runs(true), Some(&limits()));
    let sentences: usize = written.sections.iter().map(|it| it.sentences.len()).sum();
    let ids = |version| -> BTreeSet<ParagraphId> {
        let all = paragraph_ids(&written, version).into_iter();
        all.map(|(id, ..)| id).collect()
    };
    let (ours, theirs) = (ids(Internal), ids(Client));
    assert_eq!((ours.len(), theirs.len()), (sentences, sentences));
    assert!(ours.is_disjoint(&theirs));
}

/// Stored boards hold these IDs. When this fails, every report gets all its paragraphs twice.
#[test]
fn the_ids_never_change() {
    let mut desk = login_cascade();
    update(&mut desk, Internal, &CHAIN, &runs(true));
    let id = |text| with_text(&desk.board, text).id.to_string();
    assert_eq!(id(POOL), "8fb53de8-41ba-ef20-8327-e76e8fa07d89");
    let compared = "Compared with Run 1, Pay was 34% slower.";
    assert_eq!(id(compared), "484835fe-5781-e96f-fe22-64d125da6595");
}

#[test]
fn a_second_update_writes_only_what_is_different() {
    let mut desk = login_cascade();
    let runs = runs(true);
    assert!(update(&mut desk, Internal, &CHAIN, &runs).len() > 10);
    assert!(update(&mut desk, Internal, &CHAIN, &runs).is_empty());

    desk.act(vec![body(IDEA, "All 10 connections are taken.")])
        .unwrap();
    let new = update(&mut desk, Internal, &CHAIN, &runs);
    assert_eq!(new, ["All 10 connections are taken."]);
    // The other version has nothing yet, and gets its own.
    let theirs = update(&mut desk, Client, &[], &runs);
    assert!(theirs.len() > 5 && !theirs.concat().contains("connections"));
    assert!(update(&mut desk, Internal, &CHAIN, &runs).is_empty());
}

#[test]
fn a_new_card_in_the_middle_moves_nothing() {
    let mut desk = login_cascade();
    let runs = runs(true);
    update(&mut desk, Internal, &CHAIN, &runs);
    let before = desk.board.paragraphs().clone();
    desk.add(20, "The queue is full", "Nobody empties it.", hypothesis());
    desk.act(vec![Op::SetHypothesis {
        id: NodeId(20),
        verdict: Verdict::Confirmed,
    }])
    .unwrap();
    let threads = [(20, SYMPTOM, 0), (IDEA, 20, 1), (CAUSE, IDEA, 2)];
    let new = update(&mut desk, Internal, &threads, &runs);
    assert_eq!(new, ["Nobody empties it."]);
    for (id, paragraph) in &before {
        assert_eq!(desk.board.paragraphs().get(id), Some(paragraph));
    }
}

#[test]
fn what_a_person_edited_stays_and_what_an_agent_worded_follows_the_facts() {
    let mut desk = login_cascade();
    let runs = runs(true);
    update(&mut desk, Internal, &CHAIN, &runs);
    let edited = with_text(&desk.board, POOL).clone();
    desk.act(vec![reword(&edited, "The pool was too small.")])
        .unwrap();
    let cause = with_text(
        &desk.board,
        &desk.board.nodes()[&NodeId(CAUSE)].content.body,
    );
    let agent = Actor::Agent {
        name: "Writer".to_owned(),
        model: None,
        on_behalf_of: ANA,
    };
    let batch = Batch {
        id: BatchId(999),
        campaign: CampaignId(9),
        actor: agent,
        at: Timestamp::from_millis(START),
    };
    let better = reword(cause, "Without the index, a login reads every session.");
    desk.board = change(&desk.board, &batch, Action::Do(vec![better]))
        .unwrap()
        .0;
    assert!(update(&mut desk, Internal, &CHAIN, &runs).is_empty());

    desk.act(vec![body(IDEA, "Other facts."), body(CAUSE, "New facts.")])
        .unwrap();
    let new = update(&mut desk, Internal, &CHAIN, &runs);
    assert_eq!(new, ["New facts."]);
    let kept = &desk.board.paragraphs()[&edited.id];
    assert_eq!(kept.text, "The pool was too small.");
    assert_eq!(kept.edited_by, Some(ANA));
}

#[test]
fn a_finding_that_is_gone_stays_stored_and_is_back_with_its_cause() {
    let mut desk = login_cascade();
    let runs = runs(true);
    update(&mut desk, Internal, &CHAIN, &runs);
    let before = desk.board.paragraphs().clone();
    desk.act(vec![confirm(false)]).unwrap();
    assert!(update(&mut desk, Internal, &CHAIN, &runs).is_empty());
    assert_eq!(desk.board.paragraphs(), &before);
    desk.act(vec![confirm(true)]).unwrap();
    assert!(update(&mut desk, Internal, &CHAIN, &runs).is_empty());
}

/// Two requests of the same name in the same place are two sentences.
#[test]
fn the_same_names_twice_are_two_paragraphs() {
    let mut runs = runs(true);
    let judged = runs[1].result.judged.as_mut().unwrap();
    let again = judged.detected.incidents[0].clone();
    judged.detected.incidents.push(again);
    let mut desk = Desk::default();
    let new = update(&mut desk, Internal, &[], &runs);
    let mut times: BTreeMap<&String, usize> = BTreeMap::new();
    for text in &new {
        *times.entry(text).or_default() += 1;
    }
    assert_eq!(times.values().filter(|it| **it == 2).count(), 2, "{new:?}");
    assert_eq!(desk.board.paragraphs().len(), new.len());
    assert!(update(&mut desk, Internal, &[], &runs).is_empty());
}

#[test]
fn a_cause_that_is_only_an_idea_now_is_in_no_client_version() {
    let mut desk = login_cascade();
    for id in [SYMPTOM, CAUSE] {
        desk.publish(node(id));
    }
    desk.act(vec![
        Op::RemoveLink { id: LinkId(3) },
        Op::SetRole {
            id: NodeId(CAUSE),
            role: CardRole::Hypothesis,
        },
        Op::SetHypothesis {
            id: NodeId(CAUSE),
            verdict: Verdict::Confirmed,
        },
    ])
    .unwrap();
    let new = update(&mut desk, Client, &[(CAUSE, SYMPTOM, 0)], &runs(true));
    assert!(!new.concat().contains("index"), "{new:?}");
}

#[test]
fn a_file_without_some_runs_does_not_count_them() {
    let mut desk = login_cascade();
    let runs = runs(true);
    update(&mut desk, Internal, &CHAIN, &runs);
    let edited = with_text(&desk.board, POOL).clone();
    desk.act(vec![reword(&edited, "The pool was too small.")])
        .unwrap();
    let of = |runs: &[ReportRun], has_every_run| {
        let written = report(&desk.sight(Internal, &CHAIN), runs, Some(&limits()));
        let stored = as_stored(written, Internal, &desk.board, has_every_run);
        markdown(&stored, true, &words())
    };
    let all = of(&runs, true);
    assert!(all.contains("We ran 2 tests") && all.contains("Pay was furthest over"));
    let one = of(&runs[..1], false);
    assert!(one.contains("We ran 1 test on 3 March 2026."), "{one}");
    assert!(!one.contains("furthest over") && !one.contains("Load test"));
    assert!(one.contains("The pool was too small."));
}

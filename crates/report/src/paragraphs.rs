//! The sentences of a report as paragraphs of the board.

use std::collections::BTreeMap;

use redthread_core::{Board, Op, ParagraphId, ReportVersion, Section};
use sha2::{Digest, Sha256};

use crate::{About, Place, Report, Sentence};

impl From<&Place> for Section {
    fn from(place: &Place) -> Self {
        match place {
            Place::Summary => Self::Summary,
            Place::HowWeTested => Self::HowWeTested,
            Place::Results { run, scenario } => Self::Results {
                run: *run,
                scenario: scenario.clone(),
            },
            Place::Finding { cause } => Self::Finding { cause: *cause },
            Place::Recommendation { node } => Self::Recommendation { node: *node },
        }
    }
}

/// Every sentence with its place and the ID of its paragraph, in the order of the report. The same
/// sentence gets the same ID from every server and at any time, whatever is before or after it.
pub fn paragraph_ids(
    report: &Report,
    version: ReportVersion,
) -> Vec<(ParagraphId, &Place, &Sentence)> {
    let mut same: BTreeMap<(&Place, &About), usize> = BTreeMap::new();
    let mut found = Vec::new();
    for section in &report.sections {
        for sentence in &section.sentences {
            // Two requests can have the same names all the way down.
            let before = same.entry((&section.place, &sentence.about)).or_default();
            let id = id(version, &section.place, &sentence.about, *before);
            *before += 1;
            found.push((id, &section.place, sentence));
        }
    }
    found
}

/// What to write so that the stored paragraphs say what the report says. Nothing for one that a
/// person edited, and nothing for one whose facts are the same, whoever worded it.
pub fn updates(report: &Report, version: ReportVersion, board: &Board) -> Vec<Op> {
    let mut ops = Vec::new();
    for (order, (id, place, sentence)) in (0..).zip(paragraph_ids(report, version)) {
        let stored = board.paragraphs().get(&id);
        let stays = stored.is_some_and(|it| {
            let is_same = it.fixed.as_ref() == Some(&sentence.text);
            it.edited_by.is_some() || (is_same && it.rests_on == sentence.rests_on)
        });
        if stays {
            continue;
        }
        let text = sentence.text.clone();
        ops.push(write_paragraph(
            id, place, order, sentence, text, version, board,
        ));
    }
    ops
}

/// The sentence of the writer goes along, to see later whether it would say something else.
pub(crate) fn write_paragraph(
    id: ParagraphId,
    place: &Place,
    order: u32,
    written: &Sentence,
    text: String,
    version: ReportVersion,
    board: &Board,
) -> Op {
    Op::WriteParagraph {
        id,
        base_seq: board.seq(),
        version,
        section: place.into(),
        order,
        text,
        fixed: Some(written.text.clone()),
        rests_on: written.rests_on.clone(),
    }
}

/// Stored boards hold these, so nothing here may ever change.
fn id(version: ReportVersion, place: &Place, about: &About, before: usize) -> ParagraphId {
    let version = match version {
        ReportVersion::Internal => "internal",
        ReportVersion::Client => "client",
    };
    let place = match place {
        Place::Summary => vec!["summary".to_owned()],
        Place::HowWeTested => vec!["how_we_tested".to_owned()],
        Place::Results { run, scenario } => ["results".to_owned(), run.to_string()]
            .into_iter()
            .chain(scenario.clone())
            .collect(),
        Place::Finding { cause } => vec!["finding".to_owned(), cause.to_string()],
        Place::Recommendation { node } => vec!["recommendation".to_owned(), node.to_string()],
    };
    let mut sha = Sha256::new();
    // With their lengths, so that no two lists read the same.
    let mut add = |words: &[String]| {
        sha.update((words.len() as u64).to_be_bytes());
        for word in words {
            sha.update((word.len() as u64).to_be_bytes());
            sha.update(word);
        }
    };
    add(&[version.to_owned()]);
    add(&place);
    add(&about.0);
    sha.update((before as u64).to_be_bytes());
    let mut id = [0; 16];
    id.copy_from_slice(&sha.finalize()[..16]);
    ParagraphId(u128::from_be_bytes(id))
}

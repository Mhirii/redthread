//! What a stored report says now: the paragraphs of the board in the place of the sentences that
//! the writer would write.

use std::collections::BTreeSet;

use redthread_core::{Board, Op, Paragraph, ParagraphId, ReportVersion, RunId};

use crate::paragraphs::write_paragraph;
use crate::{About, Place, Report, Sentence, paragraph_ids};

/// A sentence of the report, and its paragraph once it is stored.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    pub id: ParagraphId,
    pub order: u32,
    pub place: &'a Place,
    /// What the writer says now.
    pub written: &'a Sentence,
    pub stored: Option<&'a Paragraph>,
}

/// What a person does with a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wording {
    /// Their own sentence.
    Own(String),
    /// What the writer says, which gives the paragraph back to it.
    Written,
    /// As it is, although the writer would say something else now.
    StillTrue,
}

impl<'a> Said<'a> {
    pub fn all(report: &'a Report, version: ReportVersion, board: &'a Board) -> Vec<Self> {
        (0..)
            .zip(paragraph_ids(report, version))
            .map(|(order, (id, place, written))| Self {
                id,
                order,
                place,
                written,
                stored: board.paragraphs().get(&id),
            })
            .collect()
    }

    /// The stored paragraph, as long as everything that it rested on still counts. What it says
    /// about a cause that was reopened must not be told any more.
    pub fn current(&self) -> Option<&'a Paragraph> {
        let counts = &self.written.rests_on;
        self.stored
            .filter(|it| it.rests_on.iter().all(|card| counts.contains(card)))
    }

    pub fn text(&self) -> &'a str {
        self.current()
            .map_or(&self.written.text, |paragraph| &paragraph.text)
    }

    /// What the writer would say now, when that isn't what it said back then.
    pub fn instead(&self) -> Option<&'a str> {
        let was = self.current()?.fixed.as_ref();
        (was != Some(&self.written.text)).then_some(&self.written.text)
    }

    /// `None` for one that isn't stored.
    pub fn reworded(&self, version: ReportVersion, board: &Board, wording: Wording) -> Option<Op> {
        self.stored?;
        let text = match wording {
            Wording::Own(text) => text.trim().to_owned(),
            Wording::Written => self.written.text.clone(),
            Wording::StillTrue => self.text().to_owned(),
        };
        let place = self.place;
        Some(write_paragraph(
            self.id,
            place,
            self.order,
            self.written,
            text,
            version,
            board,
        ))
    }
}

/// The report with the stored sentences in it. One that isn't stored stays as it was written. So
/// does a measured one when the report leaves runs out, because the stored one counts them too.
pub fn as_stored(
    mut report: Report,
    version: ReportVersion,
    board: &Board,
    has_every_run: bool,
) -> Report {
    let said = Said::all(&report, version, board);
    let texts = said.iter().map(|it| {
        let by_person = it.stored.is_some_and(|it| it.edited_by.is_some());
        if has_every_run || by_person || !it.written.rests_on.is_empty() {
            it.text().to_owned()
        } else {
            it.written.text.clone()
        }
    });
    let texts: Vec<String> = texts.collect();
    let sentences = report.sections.iter_mut().flat_map(|it| &mut it.sentences);
    for (sentence, text) in sentences.zip(texts) {
        sentence.text = text;
    }
    report
}

/// The runs that came since the report was written. How each one was tested is always told, so that
/// sentence tells whether the run is in it.
pub fn new_runs(said: &[Said], runs: impl Iterator<Item = RunId>) -> BTreeSet<RunId> {
    let is_new = |run: &RunId| {
        let about = About::run(*run);
        said.iter().any(|it| {
            *it.place == Place::HowWeTested && it.written.about == about && it.stored.is_none()
        })
    };
    runs.filter(is_new).collect()
}

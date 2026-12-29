//! The report as a PowerPoint file. A slide has a fixed room for its text, and what doesn't fit goes
//! to the next one. See "Export" in docs/report.md.

mod chart;
mod file;
mod picture;
mod room;
mod xml;

use std::collections::BTreeMap;

use redthread_core::{
    EvidenceContent, FileId, LinkKind, NodeId, NodeKind, ReportVersion, RunId, Timestamp,
};

use self::chart::Chart;
use self::file::{Grid, LETTERS, ROOM, Slide, TITLE_LETTERS, Visual, WIDE};
use self::room::{cut, wrap};
use crate::facts::Facts;
use crate::findings::first_symptom;
use crate::markdown::heading;
use crate::summary::summary;
use crate::verdict::Verdict;
use crate::words::{Words, fill};
use crate::{About, Cell, Place, Report, Section, Sentence, Sight, Stat, Table, stats};

pub use picture::Picture;

const MOST_ROWS: usize = 10;
/// The longest names of a table take so many lines.
const MOST_LINES: usize = 3;

/// The screenshots that show each finding, the first one first. The board hides from a client what
/// is behind a piece of evidence, so there are none in their version.
pub fn screenshots(sight: &Sight) -> BTreeMap<NodeId, Vec<FileId>> {
    if sight.version == ReportVersion::Client {
        return BTreeMap::new();
    }
    let links = sight.board.links().values();
    let shown = links.filter(|it| matches!(it.content.kind, LinkKind::Supports | LinkKind::About));
    let shown = shown.filter_map(|it| {
        let evidence = sight.board.nodes().get(&it.from)?;
        let NodeKind::Evidence {
            content: EvidenceContent::File { file },
            ..
        } = evidence.content.kind
        else {
            return None;
        };
        Some((evidence.added.at, evidence.id, it.to, file))
    });
    let mut shown: Vec<_> = shown.collect();
    shown.sort_unstable();
    let of = |cause: NodeId| {
        let chain = sight.chain(cause);
        let own = shown.iter().filter(|(_, _, card, _)| chain.contains(card));
        own.map(|(.., file)| *file).collect::<Vec<_>>()
    };
    let all = sight.causes().map(|cause| (cause.id, of(cause.id)));
    all.filter(|(_, files)| !files.is_empty()).collect()
}

/// The PowerPoint file. `pictures` has the screenshot of a finding, by its cause.
pub fn slides(
    report: &Report,
    facts: &Facts,
    pictures: BTreeMap<NodeId, Picture>,
    words: &Words,
) -> std::io::Result<Vec<u8>> {
    let slides = Writer { facts, words }.all(report, pictures);
    file::write(&report.title, &slides, &words.report.slides)
}

struct Writer<'a> {
    facts: &'a Facts<'a>,
    words: &'a Words,
}

impl Writer<'_> {
    fn all(&self, report: &Report, mut pictures: BTreeMap<NodeId, Picture>) -> Vec<Slide> {
        let mut about = vec![report.about.clone()];
        if self.facts.sight.version == ReportVersion::Internal {
            about.push(self.words.report.version.clone());
        }
        let mut slides = vec![Slide::first(report.title.clone(), about)];
        let mut now = None;
        let mut number = 0;
        for section in &report.sections {
            let part = section.place.part();
            number = if now == Some(part) { number + 1 } else { 1 };
            now = Some(part);
            let name = heading(part, self.words);
            let mut below = None;
            let mut own = Pages::new(name, &section.heading);
            match &section.place {
                Place::HowWeTested => own.title = name.to_owned(),
                Place::Summary => {
                    own.title = name.to_owned();
                    own.part = report.title.clone();
                    // The big numbers are those of now, and the sentences can be older or a person's.
                    if *section == summary(self.facts, self.words) {
                        own.stats(stats(self.facts, self.words));
                    }
                }
                Place::Results {
                    run,
                    scenario: Some(scenario),
                } => {
                    let run = self.facts.runs.iter().find(|it| it.id == *run);
                    let run = run.map(|it| it.called(self.words)).unwrap_or_default();
                    let values = [("run", run.as_str()), ("scenario", scenario.as_str())];
                    own.title = fill(&self.words.report.slides.scenario, &values);
                }
                Place::Results { run, .. } => {
                    below = self.verdict(*run).filter(|verdict| {
                        let mut said = section.sentences.iter();
                        said.any(|it| it.text == *verdict)
                    });
                    if let Some(visual) = self.chart_with(*run, below.clone()) {
                        own.whole(visual);
                    } else {
                        below = None;
                    }
                }
                Place::Finding { cause } => {
                    own.title = self.numbered(number, &section.heading);
                    let picture = pictures.remove(cause).map(|picture| Visual::Picture {
                        about: section.heading.clone(),
                        picture,
                    });
                    let symptom = first_symptom(self.facts.sight, *cause);
                    let chart = || symptom.and_then(|(run, start)| self.chart_at(run, start));
                    if let Some(visual) = picture.or_else(chart) {
                        own.beside(visual);
                    }
                }
                Place::Recommendation { .. } => {
                    own.title = self.numbered(number, &section.heading);
                }
            }
            self.fill(&mut own, section, below.as_deref());
            slides.extend(own.done(&self.words.report.slides.next));
        }
        slides
    }

    fn numbered(&self, number: usize, title: &str) -> String {
        let number = number.to_string();
        let values = [("number", number.as_str()), ("title", title)];
        fill(&self.words.report.numbered, &values)
    }

    /// What was found matters most, and at the end it could be alone on a second slide. Only a run
    /// that says nothing about the application comes before it.
    fn causes_first(&self, sentences: &mut [&Sentence]) {
        let causes = About::kind("causes");
        if !sentences.iter().any(|it| it.about == causes) {
            return;
        }
        let spoiled = self.facts.runs.iter().filter(|it| it.is_spoiled());
        let spoiled: Vec<About> = spoiled.map(|it| About::kind("went").with(it.id)).collect();
        sentences.sort_by_key(|it| match &it.about {
            about if spoiled.contains(about) => 0,
            about if *about == causes => 1,
            _ => 2,
        });
    }

    /// Without the sentence that stands below its chart.
    fn fill(&self, pages: &mut Pages, section: &Section, below: Option<&str>) {
        let mut sentences: Vec<&Sentence> = section.sentences.iter().collect();
        if section.place == Place::Summary {
            self.causes_first(&mut sentences);
        }
        sentences.retain(|it| below != Some(it.text.as_str()));
        for sentence in sentences {
            // An empty line only sets paragraphs apart, and each line is one here.
            for line in sentence.text.lines().map(str::trim) {
                if !line.is_empty() {
                    pages.text(line);
                }
            }
        }
        for table in &section.tables {
            pages.table(self.grid(table), table.note.as_deref());
        }
    }

    /// Those over a limit first, and then as many others as fit.
    fn grid(&self, table: &Table) -> Grid {
        let widths = widths(table);
        let is_over = |row: &&Vec<Cell>| row.iter().any(|it| it.is_over);
        let (over, others): (Vec<_>, Vec<_>) = table.rows.iter().partition(is_over);
        let mut grid = Grid {
            columns: table.columns.clone(),
            widths,
            rows: Vec::new(),
            more: None,
        };
        // The note and the number of missing rows come below.
        let room = ROOM - 2 * file::NOTE;
        for row in over.into_iter().chain(others).take(MOST_ROWS) {
            let cells = row.iter().zip(&grid.widths);
            let cells = cells.map(|(cell, width)| Cell {
                text: cut(
                    &plain(&cell.text),
                    file::CELL_LETTERS,
                    width - file::CELL_SIDES,
                    MOST_LINES,
                ),
                is_over: cell.is_over,
            });
            grid.rows.push(cells.collect());
            if grid.height() > room {
                grid.rows.pop();
                break;
            }
        }
        let (shown, all) = (grid.rows.len(), table.rows.len());
        if shown < all {
            let values = [("shown", &*shown.to_string()), ("count", &all.to_string())];
            grid.more = Some(fill(&self.words.report.slides.rows, &values));
        }
        grid
    }

    /// Users and response time of the whole run.
    fn chart(&self, run: RunId) -> Option<Visual> {
        let run = self.facts.runs.iter().find(|it| it.id == run)?;
        let scenarios = &run.result.scenarios;
        let whole = scenarios.iter().find(|it| it.name.is_none());
        let whole = whole.or_else(|| scenarios.first())?;
        let chart = Chart::new(
            &run.drawn(&whole.points),
            &run.result.left_out,
            self.facts.zone,
        )?;
        let name = run.called(self.words);
        Some(Visual::Chart {
            about: fill(&self.words.report.slides.chart, &[("run", &name)]),
            chart,
            caption: None,
        })
    }

    fn verdict(&self, run: RunId) -> Option<String> {
        let run = self.facts.runs.iter().find(|it| it.id == run)?;
        Some(Verdict::of(run, self.facts).alone(self.words))
    }

    fn chart_with(&self, run: RunId, below: Option<String>) -> Option<Visual> {
        let mut visual = self.chart(run)?;
        if let Visual::Chart { caption, .. } = &mut visual {
            *caption = below;
        }
        Some(visual)
    }

    /// With the run and the time that a finding is about below it.
    fn chart_at(&self, run: RunId, start: Option<Timestamp>) -> Option<Visual> {
        let mut visual = self.chart(run)?;
        let name = self
            .facts
            .runs
            .iter()
            .find(|it| it.id == run)?
            .called(self.words);
        let said = &self.words.report.slides;
        if let Visual::Chart { caption, .. } = &mut visual {
            *caption = Some(match start {
                Some(start) => {
                    let time = self.facts.clock().minute(start);
                    fill(&said.began, &[("run", &name), ("time", &time)])
                }
                None => name,
            });
        }
        Some(visual)
    }
}

/// On one line.
fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Names get what the numbers leave, and texts share it.
fn widths(table: &Table) -> Vec<u32> {
    const NUMBER: u32 = 90;
    let count = |is_number| {
        let columns = table.columns.iter().filter(|it| it.is_number == is_number);
        u32::try_from(columns.count()).unwrap_or(1)
    };
    let left = WIDE.saturating_sub(count(true) * NUMBER);
    let text = left / count(false).max(1);
    let columns = table.columns.iter();
    columns
        .map(|it| if it.is_number { NUMBER } else { text })
        .collect()
}

/// The slides of one section, filled from the top.
struct Pages {
    part: String,
    title: String,
    done: Vec<Slide>,
    now: Slide,
}

impl Pages {
    fn new(part: &str, title: &str) -> Self {
        Self {
            part: part.to_owned(),
            title: title.to_owned(),
            done: Vec::new(),
            now: Slide::default(),
        }
    }

    fn turn(&mut self) {
        self.done.push(std::mem::take(&mut self.now));
    }

    fn stats(&mut self, stats: Vec<Stat>) {
        self.now.stats = stats;
    }

    /// On a slide of its own.
    fn whole(&mut self, visual: Visual) {
        self.now.visual = Some(visual);
        self.turn();
    }

    /// Next to the text.
    fn beside(&mut self, visual: Visual) {
        self.now.visual = Some(visual);
        self.now.is_beside = true;
    }

    fn text(&mut self, line: &str) {
        let height = |lines: usize| file::paragraph(lines);
        let mut rest = line;
        while !rest.is_empty() {
            let lines = wrap(rest, LETTERS, self.now.text_width());
            let left = self.now.left();
            if height(lines.len()) <= left {
                self.now.lines.push(rest.to_owned());
                return;
            }
            // Only one that is longer than a whole slide is cut in two.
            if !self.now.lines.is_empty() {
                self.turn();
                continue;
            }
            let fitting = (1..lines.len()).rev().find(|count| height(*count) <= left);
            let end = lines[fitting.unwrap_or(1) - 1].end;
            self.now.lines.push(rest[..end].trim_end().to_owned());
            rest = &rest[end..];
            self.turn();
        }
    }

    fn table(&mut self, grid: Grid, note: Option<&str>) {
        let notes = [grid.more.clone(), note.map(str::to_owned)];
        let notes: Vec<String> = notes.into_iter().flatten().collect();
        let below = u32::try_from(notes.len()).unwrap_or(0) * file::NOTE;
        let is_free = self.now.table.is_none() && !self.now.is_beside;
        if !is_free || grid.height() + below > self.now.left() {
            self.turn();
        }
        self.now.notes = notes;
        self.now.table = Some(grid);
    }

    /// `next` names the second one and those after it.
    fn done(mut self, next: &str) -> Vec<Slide> {
        // One with nothing but a title still says that.
        if !self.now.is_empty() || self.done.is_empty() {
            self.turn();
        }
        let title = plain(&self.title);
        for (at, slide) in self.done.iter_mut().enumerate() {
            let number = (at + 1).to_string();
            let full = if at == 0 {
                title.clone()
            } else {
                // The number stays, however long the title is.
                let short = cut(&title, TITLE_LETTERS, WIDE - 60, 2);
                fill(next, &[("title", &short), ("number", &number)])
            };
            slide.title = cut(&full, TITLE_LETTERS, WIDE, 2);
            slide.part = self.part.clone();
        }
        self.done
    }
}

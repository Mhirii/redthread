//! Slides, and the zip of XML files that PowerPoint opens.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::chart::Chart;
use super::picture::Picture;
use super::room::wrap;
use super::xml::{Area, HEAD, Ink, Look, NAMES, escaped, field, frame, label, picture, relations};
use crate::words::SlideWords;
use crate::{Cell, Column, Stat};

// All in points, on a slide of 960 by 540. The fields of `parts/layout-text.xml` stand in the same
// places.
const LEFT: u32 = 48;
pub(super) const WIDE: u32 = 864;
const TOP: u32 = 122;
/// For everything below the title.
pub(super) const ROOM: u32 = 374;
/// The text when something stands beside it.
const NARROW: u32 = 350;
const GAP: u32 = 24;
const STATS: u32 = 100;

pub(super) const TITLE_LETTERS: u32 = 26;
pub(super) const LETTERS: u32 = 16;
pub(super) const CELL_LETTERS: u32 = 12;
/// Left and right of the text in a cell.
pub(super) const CELL_SIDES: u32 = 16;
const CELL_EDGE: u32 = 4;
/// One line under a table.
pub(super) const NOTE: u32 = 22;
const CAPTION: u32 = 24;

/// How high a paragraph is, with the space before it.
pub(super) fn paragraph(lines: usize) -> u32 {
    u32::try_from(lines).unwrap_or(u32::MAX / 100) * 19 + 8
}

#[derive(Clone, Debug)]
pub(super) enum Visual {
    Chart {
        chart: Chart,
        /// For someone who can't see it.
        about: String,
        caption: Option<String>,
    },
    Picture {
        picture: Picture,
        about: String,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Grid {
    pub columns: Vec<Column>,
    /// Of each column.
    pub widths: Vec<u32>,
    pub rows: Vec<Vec<Cell>>,
    /// How many rows are missing.
    pub more: Option<String>,
}

impl Grid {
    fn row_height<'a>(&self, texts: impl Iterator<Item = &'a str>) -> u32 {
        let lines = texts.zip(&self.widths);
        let lines = lines.map(|(text, width)| wrap(text, CELL_LETTERS, width - CELL_SIDES).len());
        u32::try_from(lines.max().unwrap_or(1)).unwrap_or(1) * 15 + 2 * CELL_EDGE
    }

    fn heights(&self) -> Vec<u32> {
        let head = self.row_height(self.columns.iter().map(|it| it.name.as_str()));
        let rows = self.rows.iter();
        let rows = rows.map(|row| self.row_height(row.iter().map(|it| it.text.as_str())));
        [head].into_iter().chain(rows).collect()
    }

    pub fn height(&self) -> u32 {
        self.heights().iter().sum()
    }

    fn xml(&self) -> String {
        let mut out = "<a:tbl><a:tblPr firstRow=\"1\" bandRow=\"1\"/><a:tblGrid>".to_owned();
        for width in &self.widths {
            let _ = write!(out, "<a:gridCol w=\"{}\"/>", width * 12_700);
        }
        out.push_str("</a:tblGrid>");
        let heights = self.heights();
        let row =
            |height: u32, cells: String| format!("<a:tr h=\"{}\">{cells}</a:tr>", height * 12_700);
        let head = Look {
            size: CELL_LETTERS,
            is_bold: true,
            ink: Ink::Paper,
        };
        let names = self
            .columns
            .iter()
            .map(|it| cell(head, Ink::Head, it.is_number, &it.name));
        out += &row(heights[0], names.collect());
        for (at, (cells, height)) in self.rows.iter().zip(&heights[1..]).enumerate() {
            let back = if at % 2 == 0 { Ink::Paper } else { Ink::Band };
            let cells = cells.iter().zip(&self.columns).map(|(it, column)| {
                let look = Look {
                    size: CELL_LETTERS,
                    is_bold: it.is_over,
                    ink: if it.is_over { Ink::Over } else { Ink::Text },
                };
                cell(look, back, column.is_number, &it.text)
            });
            out += &row(*height, cells.collect());
        }
        out + "</a:tbl>"
    }
}

fn cell(look: Look, back: Ink, is_number: bool, text: &str) -> String {
    let side = if is_number { "r" } else { "l" };
    let (sides, edge) = (CELL_SIDES / 2 * 12_700, CELL_EDGE * 12_700);
    format!(
        "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr algn=\"{side}\"/>{}</a:p></a:txBody>\
         <a:tcPr marL=\"{sides}\" marR=\"{sides}\" marT=\"{edge}\" marB=\"{edge}\" anchor=\"ctr\">{}{}\
         </a:tcPr></a:tc>",
        look.run(text),
        ["lnL", "lnR", "lnT", "lnB"]
            .map(|it| format!("<a:{it} w=\"0\"><a:noFill/></a:{it}>"))
            .concat(),
        back.fill()
    )
}

#[derive(Clone, Debug, Default)]
pub(super) struct Slide {
    is_first: bool,
    /// Of the report, above the title.
    pub part: String,
    pub title: String,
    pub stats: Vec<Stat>,
    pub lines: Vec<String>,
    pub visual: Option<Visual>,
    /// The visual stands next to the text.
    pub is_beside: bool,
    pub table: Option<Grid>,
    /// Under the table.
    pub notes: Vec<String>,
}

impl Slide {
    pub fn first(title: String, about: Vec<String>) -> Self {
        Self {
            is_first: true,
            title,
            lines: about,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
            && self.visual.is_none()
            && self.table.is_none()
            && self.stats.is_empty()
    }

    pub fn text_width(&self) -> u32 {
        if self.is_beside { NARROW } else { WIDE }
    }

    fn stats_height(&self) -> u32 {
        if self.stats.is_empty() { 0 } else { STATS }
    }

    fn text_height(&self) -> u32 {
        let lines = self.lines.iter();
        let heights = lines.map(|it| paragraph(wrap(it, LETTERS, self.text_width()).len()));
        heights.sum()
    }

    /// Below the text, with a gap for what comes there.
    fn below(&self) -> u32 {
        let gap = if self.lines.is_empty() { 0 } else { 14 };
        self.stats_height() + self.text_height() + gap
    }

    /// How much room there still is.
    pub fn left(&self) -> u32 {
        let used = match &self.table {
            Some(_) => ROOM,
            None if self.lines.is_empty() => self.stats_height(),
            None => self.below(),
        };
        ROOM.saturating_sub(used)
    }

    fn xml(&self, footer: &str) -> String {
        let mut shapes = String::new();
        let one = |text: &str| [text.to_owned()];
        if self.is_first {
            shapes += &field(2, "Title", "type=\"ctrTitle\"", None, &one(&self.title));
            shapes += &field(
                3,
                "Subtitle",
                "type=\"subTitle\" idx=\"1\"",
                None,
                &self.lines,
            );
        } else {
            shapes += &field(2, "Title", "type=\"title\"", None, &one(&self.title));
            shapes += &field(
                3,
                "Part",
                "type=\"body\" sz=\"quarter\" idx=\"10\"",
                None,
                &one(&self.part),
            );
            shapes += &self.stats_xml();
            if !self.lines.is_empty() {
                let height = if self.table.is_some() {
                    self.text_height()
                } else {
                    ROOM - self.stats_height()
                };
                let area = Area {
                    x: LEFT,
                    y: TOP + self.stats_height(),
                    width: self.text_width(),
                    height,
                };
                shapes += &field(
                    4,
                    "Text",
                    "type=\"body\" idx=\"1\"",
                    Some(area),
                    &self.lines,
                );
            }
            shapes += &self.table_xml();
            shapes += &self.visual_xml();
            shapes += &field(
                5,
                "Footer",
                "type=\"ftr\" sz=\"quarter\" idx=\"11\"",
                None,
                &one(footer),
            );
            shapes += NUMBER;
        }
        format!(
            "{HEAD}<p:sld {NAMES}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/>\
             <p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree></p:cSld>\
             <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
        )
    }

    fn stats_xml(&self) -> String {
        let count = u32::try_from(self.stats.len()).unwrap_or(1).max(1);
        let width = (WIDE - GAP * (count - 1)) / count;
        let mut out = String::new();
        for (at, stat) in (0..).zip(&self.stats) {
            let area = Area {
                x: LEFT + at * (width + GAP),
                y: TOP,
                width,
                height: STATS - 12,
            };
            let value = Look {
                size: 32,
                is_bold: true,
                ink: Ink::Lead,
            };
            let name = Look {
                size: 12,
                is_bold: false,
                ink: Ink::Muted,
            };
            let lines = [(value, stat.value.as_str()), (name, stat.name.as_str())];
            out += &label(20 + at, "Number that matters", area, &lines);
        }
        out
    }

    fn table_xml(&self) -> String {
        let Some(table) = &self.table else {
            return String::new();
        };
        let area = Area {
            x: LEFT,
            y: TOP + self.below(),
            width: table.widths.iter().sum(),
            height: table.height(),
        };
        let mut out = frame(10, "Table", "", area, "table", &table.xml());
        let small = Look {
            size: 12,
            is_bold: false,
            ink: Ink::Muted,
        };
        let notes: Vec<(Look, &str)> = self.notes.iter().map(|it| (small, it.as_str())).collect();
        if !notes.is_empty() {
            let area = Area {
                y: area.y + area.height + 6,
                width: WIDE,
                height: NOTE * u32::try_from(notes.len()).unwrap_or(1) - 6,
                ..area
            };
            out += &label(11, "Notes", area, &notes);
        }
        out
    }

    fn visual_xml(&self) -> String {
        let Some(visual) = &self.visual else {
            return String::new();
        };
        let x = if self.is_beside {
            LEFT + NARROW + GAP
        } else {
            LEFT
        };
        let area = Area {
            x,
            y: TOP,
            width: LEFT + WIDE - x,
            height: ROOM,
        };
        match visual {
            Visual::Picture { picture: it, about } => {
                let mut area = area.fit(it.width, it.height);
                // Level with the first line of the text.
                area.y = TOP;
                picture(12, "rId2", about, area)
            }
            Visual::Chart { about, caption, .. } => {
                let height = if caption.is_some() {
                    ROOM - CAPTION
                } else {
                    ROOM
                };
                let place = Area { height, ..area };
                let inside = "<c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" \
                              r:id=\"rId2\"/>";
                let mut out = frame(12, "Chart", about, place, "chart", inside);
                if let Some(caption) = caption {
                    let look = Look {
                        size: 12,
                        is_bold: false,
                        ink: Ink::Muted,
                    };
                    let area = Area {
                        y: TOP + height + 6,
                        height: CAPTION - 6,
                        ..area
                    };
                    out += &label(13, "Caption", area, &[(look, caption)]);
                }
                out
            }
        }
    }
}

const NUMBER: &str = "<p:sp><p:nvSpPr><p:cNvPr id=\"6\" name=\"Number\"/><p:cNvSpPr>\
    <a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldNum\" sz=\"quarter\" idx=\"12\"/>\
    </p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:fld \
    id=\"{5B1C7E0A-3F52-4E1D-9C44-0A6E5D3B2F10}\" type=\"slidenum\"><a:rPr lang=\"en-US\"/>\
    <a:t>‹#›</a:t></a:fld><a:endParaRPr lang=\"en-US\"/></a:p></p:txBody></p:sp>";

const KIND: &str = "application/vnd.openxmlformats-officedocument";

/// The parts of the file, collected before they are packed.
struct Parts {
    zip: ZipWriter<Cursor<Vec<u8>>>,
    types: String,
}

impl Parts {
    fn add(&mut self, name: &str, content: &[u8]) -> std::io::Result<()> {
        self.zip.start_file(name, SimpleFileOptions::default())?;
        self.zip.write_all(content)
    }

    fn typed(&mut self, name: &str, kind: &str, content: &str) -> std::io::Result<()> {
        let _ = write!(
            self.types,
            "<Override PartName=\"/{name}\" ContentType=\"{kind}\"/>"
        );
        self.add(name, content.as_bytes())
    }
}

pub(super) fn write(title: &str, slides: &[Slide], words: &SlideWords) -> std::io::Result<Vec<u8>> {
    let mut parts = Parts {
        zip: ZipWriter::new(Cursor::new(Vec::new())),
        types: String::new(),
    };
    let point = |id: &str, kind, target: &str| (id.to_owned(), kind, target.to_owned());
    for (name, kind, content) in [
        ("theme/theme1", "theme+xml", include_str!("parts/theme.xml")),
        (
            "slideMasters/slideMaster1",
            "presentationml.slideMaster+xml",
            include_str!("parts/master.xml"),
        ),
        (
            "slideLayouts/slideLayout1",
            "presentationml.slideLayout+xml",
            include_str!("parts/layout-title.xml"),
        ),
        (
            "slideLayouts/slideLayout2",
            "presentationml.slideLayout+xml",
            include_str!("parts/layout-text.xml"),
        ),
    ] {
        parts.typed(
            &format!("ppt/{name}.xml"),
            &format!("{KIND}.{kind}"),
            content,
        )?;
    }
    let master = relations(&[
        point("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
        point("rId2", "slideLayout", "../slideLayouts/slideLayout2.xml"),
        point("rId3", "theme", "../theme/theme1.xml"),
    ]);
    parts.add(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        master.as_bytes(),
    )?;
    let of_layout = relations(&[point(
        "rId1",
        "slideMaster",
        "../slideMasters/slideMaster1.xml",
    )]);
    for at in 1..=2 {
        let name = format!("ppt/slideLayouts/_rels/slideLayout{at}.xml.rels");
        parts.add(&name, of_layout.as_bytes())?;
    }

    let mut all = vec![
        point("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
        point("rId2", "theme", "theme/theme1.xml"),
    ];
    let mut list = String::new();
    for (at, slide) in slides.iter().enumerate() {
        let number = at + 1;
        let layout = if slide.is_first { 1 } else { 2 };
        let mut own = vec![(
            "rId1".to_owned(),
            "slideLayout",
            format!("../slideLayouts/slideLayout{layout}.xml"),
        )];
        match &slide.visual {
            Some(Visual::Chart { chart, .. }) => {
                let name = format!("charts/chart{number}.xml");
                let kind = format!("{KIND}.drawingml.chart+xml");
                parts.typed(&format!("ppt/{name}"), &kind, &chart.xml(words))?;
                own.push(("rId2".to_owned(), "chart", format!("../{name}")));
            }
            Some(Visual::Picture { picture, .. }) => {
                let end = if picture.is_png { "png" } else { "jpeg" };
                let name = format!("media/image{number}.{end}");
                parts.add(&format!("ppt/{name}"), &picture.bytes)?;
                own.push(("rId2".to_owned(), "image", format!("../{name}")));
            }
            None => {}
        }
        let name = format!("slides/slide{number}.xml");
        let kind = format!("{KIND}.presentationml.slide+xml");
        parts.typed(&format!("ppt/{name}"), &kind, &slide.xml(title))?;
        let file = format!("ppt/slides/_rels/slide{number}.xml.rels");
        parts.add(&file, relations(&own).as_bytes())?;
        let id = format!("rId{}", number + 2);
        let _ = write!(list, "<p:sldId id=\"{}\" r:id=\"{id}\"/>", 255 + number);
        all.push((id, "slide", name));
    }
    parts.add(
        "ppt/_rels/presentation.xml.rels",
        relations(&all).as_bytes(),
    )?;
    let deck = format!(
        "{HEAD}<p:presentation {NAMES}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" \
         r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{list}</p:sldIdLst><p:sldSz cx=\"12192000\" \
         cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>"
    );
    let kind = format!("{KIND}.presentationml.presentation.main+xml");
    parts.typed("ppt/presentation.xml", &kind, &deck)?;
    let core = format!(
        "{HEAD}<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        escaped(title)
    );
    let kind = "application/vnd.openxmlformats-package.core-properties+xml";
    parts.typed("docProps/core.xml", kind, &core)?;
    let core =
        "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
    let root = relations(&[point("rId1", "officeDocument", "ppt/presentation.xml")]);
    let root = root.replace(
        "</Relationships>",
        &format!("<Relationship Id=\"rId2\" Type=\"{core}\" Target=\"docProps/core.xml\"/></Relationships>"),
    );
    parts.add("_rels/.rels", root.as_bytes())?;
    let types = format!(
        "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" \
         ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>{}</Types>",
        parts.types
    );
    parts.add("[Content_Types].xml", types.as_bytes())?;
    Ok(parts.zip.finish()?.into_inner())
}

//! What a query has to give for each kind of drawing, and the drawing made from it.

use std::collections::BTreeSet;

use redthread_analysis::{Answer, Cell, MAX_ROWS, Sentence};
use redthread_core::{DrawingKind, FileId, Millis, Timestamp};
use serde::Serialize;

/// For whoever writes a query for a card, such as an AI agent.
pub const DRAWING_COLUMNS: &str = "\
    The query of a drawing names its columns like this, in any order and with no others. \
    curve: at (a time) and value (a number), with limit (a number) and unit (such as ms or %) if \
    you like; one row for each time. \
    bars: name and value (a number, not below 0), with unit and red if you like. \
    heat: name (the row), across (the column) and value (a number, not below 0). The highest value \
    is the darkest. \
    values: name and value (anything), with red if you like. \
    log: at (a time or a text) and words, with red if you like. \
    trace: name, start and length (both in milliseconds), with red if you like. \
    red is true for what the evidence is about. In bars and values, and in each column of heat, a \
    name comes once. plan and code can't come from a query. A drawing takes at most 500 rows.";

/// Those it needs, and those it can have. `None` when a query can't give this kind.
fn columns_of(kind: DrawingKind) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match kind {
        DrawingKind::Curve => (&["at", "value"], &["limit", "unit"]),
        DrawingKind::Bars => (&["name", "value"], &["unit", "red"]),
        DrawingKind::Heat => (&["name", "across", "value"], &[]),
        DrawingKind::Values => (&["name", "value"], &["red"]),
        DrawingKind::Log => (&["at", "words"], &["red"]),
        DrawingKind::Trace => (&["name", "start", "length"], &["red"]),
        DrawingKind::Plan | DrawingKind::Code => return None,
    })
}

/// Whether a query with these columns can give such a drawing. The error says what is wrong, for
/// whoever wrote it.
fn check_columns(kind: DrawingKind, columns: &[&str]) -> Result<(), Sentence> {
    let Some((needed, more)) = columns_of(kind) else {
        return Err(Sentence::new(
            "A plan or code can't be drawn from a query. Use another kind of drawing.",
        ));
    };
    let missing = needed.iter().find(|name| !columns.contains(name));
    if let Some(missing) = missing {
        return Err(Sentence::new(format!(
            "The query has no column {missing}. This drawing needs {}.",
            needed.join(", ")
        )));
    }
    let known = |name: &&str| needed.contains(name) || more.contains(name);
    if let Some(other) = columns.iter().find(|name| !known(name)) {
        return Err(Sentence::new(format!(
            "This drawing has no column {other}. It takes {}.",
            [needed, more].concat().join(", ")
        )));
    }
    Ok(())
}

/// The front end's `Drawing` in `web/src/api/evidence.ts`, without what no query gives.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Drawing {
    Curve {
        points: Vec<(Timestamp, f64)>,
        limit: Option<f64>,
        unit: String,
    },
    Log {
        lines: Vec<LogLine>,
    },
    Trace {
        steps: Vec<Step>,
    },
    Values {
        rows: Vec<Value>,
    },
    Bars {
        bars: Vec<Bar>,
        unit: String,
    },
    Heat {
        columns: Vec<String>,
        rows: Vec<HeatRow>,
    },
}

#[derive(Debug, PartialEq, Serialize)]
pub struct LogLine {
    /// A time is written as ISO 8601. The front end shows it in the reader's timezone.
    pub at: String,
    pub words: String,
    pub red: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Step {
    pub name: String,
    pub start: Millis,
    pub length: Millis,
    pub red: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Value {
    pub name: String,
    pub value: String,
    pub red: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Bar {
    pub name: String,
    pub value: f64,
    pub red: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct HeatRow {
    pub name: String,
    /// From 0 to 1, for each column.
    pub shares: Vec<f64>,
}

/// What a card shows.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Evidence {
    Drawing {
        drawing: Drawing,
    },
    Text {
        text: String,
    },
    /// To be fetched as a download.
    Picture {
        file: FileId,
    },
    /// What it points at isn't there.
    Missing,
}

type Made<T> = Result<T, Sentence>;

/// An answer whose columns are found by name.
struct Table(Answer);

impl Table {
    fn place(&self, name: &str) -> Option<usize> {
        self.0.columns.iter().position(|column| column == name)
    }

    fn cell<'a>(&self, row: &'a [Cell], name: &str) -> &'a Cell {
        let cell = self.place(name).and_then(|place| row.get(place));
        cell.unwrap_or(&Cell::Nothing)
    }

    fn number(&self, row: &[Cell], name: &str) -> Made<f64> {
        #[expect(clippy::cast_precision_loss, reason = "a drawing needs no more")]
        let number = match self.cell(row, name) {
            Cell::Whole(whole) => Some(*whole as f64),
            Cell::Number(number) if number.is_finite() => Some(*number),
            _ => None,
        };
        number.ok_or_else(|| Sentence::new(format!("{name} has to be a number in every row.")))
    }

    fn amount(&self, row: &[Cell], name: &str) -> Made<f64> {
        let number = self.number(row, name)?;
        if number < 0.0 {
            return Err(Sentence::new(format!("{name} can't be below 0.")));
        }
        Ok(number)
    }

    fn millis(&self, row: &[Cell], name: &str) -> Made<Millis> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it isn't below 0, and a cast stops at the highest"
        )]
        let millis = self.amount(row, name)?.round() as u64;
        Ok(Millis(millis))
    }

    fn text(&self, row: &[Cell], name: &str) -> Made<String> {
        let text = words_of(self.cell(row, name));
        text.ok_or_else(|| Sentence::new(format!("{name} is empty in some rows.")))
    }

    fn red(&self, row: &[Cell]) -> Made<bool> {
        match self.cell(row, "red") {
            Cell::Nothing => Ok(false),
            Cell::Yes(red) => Ok(*red),
            _ => Err(Sentence::new("red has to be true or false.")),
        }
    }

    /// The same for the whole drawing, so the first row says it.
    fn unit(&self) -> Made<String> {
        match self.0.rows.first() {
            Some(row) if self.place("unit").is_some() => self.text(row, "unit"),
            _ => Ok(String::new()),
        }
    }

    fn map<T>(&self, each: impl Fn(&[Cell]) -> Made<T>) -> Made<Vec<T>> {
        self.0.rows.iter().map(|row| each(row)).collect()
    }
}

fn once<'a>(names: impl Iterator<Item = &'a String>) -> Made<()> {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(Sentence::new(format!(
                "The name {name} comes twice. Group by it, so that it comes once."
            )));
        }
    }
    Ok(())
}

/// As text, with a time in ISO 8601. Nothing for nothing.
fn words_of(cell: &Cell) -> Option<String> {
    Some(match cell {
        Cell::Nothing => return None,
        Cell::Yes(yes) => yes.to_string(),
        Cell::Whole(whole) => whole.to_string(),
        Cell::Number(number) => rounded(*number),
        Cell::At(at) => time_text(*at),
        Cell::Text(text) => text.clone(),
    })
}

pub(crate) fn time_text(at: Timestamp) -> String {
    let millis = at.as_millis();
    let time = jiff::Timestamp::from_millisecond(millis);
    time.map_or_else(|_| millis.to_string(), |time| time.to_string())
}

/// With four digits that mean something, or all of them before the point.
fn rounded(number: f64) -> String {
    if number == 0.0 || !number.is_finite() {
        return number.to_string();
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "between 0 and 15"
    )]
    let digits = (3.0 - number.abs().log10().floor()).clamp(0.0, 15.0) as usize;
    let text = format!("{number:.digits$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// The error is for whoever wrote the query. It never draws a part of the answer.
pub(crate) fn drawing_of(kind: DrawingKind, answer: Answer) -> Made<Drawing> {
    let columns: Vec<&str> = answer.columns.iter().map(String::as_str).collect();
    check_columns(kind, &columns)?;
    if answer.cut.is_some() {
        return Err(Sentence::new(format!(
            "The query gives more than a drawing takes, which is {MAX_ROWS} rows. Group them, such \
             as with date_bin."
        )));
    }
    let table = Table(answer);
    Ok(match kind {
        DrawingKind::Curve => curve(&table)?,
        DrawingKind::Bars => {
            let bars = table.map(|row| {
                Ok(Bar {
                    name: table.text(row, "name")?,
                    value: table.amount(row, "value")?,
                    red: table.red(row)?,
                })
            })?;
            once(bars.iter().map(|bar| &bar.name))?;
            let unit = table.unit()?;
            Drawing::Bars { bars, unit }
        }
        DrawingKind::Values => {
            let rows = table.map(|row| {
                Ok(Value {
                    name: table.text(row, "name")?,
                    value: table.text(row, "value")?,
                    red: table.red(row)?,
                })
            })?;
            once(rows.iter().map(|row| &row.name))?;
            Drawing::Values { rows }
        }
        DrawingKind::Log => Drawing::Log {
            lines: table.map(|row| {
                Ok(LogLine {
                    at: table.text(row, "at")?,
                    words: table.text(row, "words")?,
                    red: table.red(row)?,
                })
            })?,
        },
        DrawingKind::Trace => Drawing::Trace {
            steps: table.map(|row| {
                Ok(Step {
                    name: table.text(row, "name")?,
                    start: table.millis(row, "start")?,
                    length: table.millis(row, "length")?,
                    red: table.red(row)?,
                })
            })?,
        },
        // `check_columns` let no other through.
        DrawingKind::Heat | DrawingKind::Plan | DrawingKind::Code => heat(&table)?,
    })
}

fn curve(table: &Table) -> Made<Drawing> {
    let mut points = table.map(|row| {
        let Cell::At(at) = table.cell(row, "at") else {
            return Err(Sentence::new("at has to be a time in every row."));
        };
        Ok((*at, table.number(row, "value")?))
    })?;
    points.sort_by_key(|(at, _)| *at);
    if points.windows(2).any(|two| two[0].0 == two[1].0) {
        return Err(Sentence::new(
            "The same time comes twice. A curve is one line, so it has one value for each time.",
        ));
    }
    let limit = match table.0.rows.first() {
        Some(row) if *table.cell(row, "limit") != Cell::Nothing => {
            Some(table.number(row, "limit")?)
        }
        _ => None,
    };
    Ok(Drawing::Curve {
        points,
        limit,
        unit: table.unit()?,
    })
}

fn heat(table: &Table) -> Made<Drawing> {
    let mut across: Vec<&Cell> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for row in &table.0.rows {
        let column = table.cell(row, "across");
        if !across.contains(&column) {
            across.push(column);
        }
        let name = table.text(row, "name")?;
        if !names.contains(&name) {
            names.push(name);
        }
    }
    // Times and numbers go from the lowest. Anything else stays as the query ordered it.
    if across.iter().all(|cell| matches!(cell, Cell::At(_))) {
        across.sort_by_key(|cell| match cell {
            Cell::At(at) => at.as_millis(),
            _ => 0,
        });
    } else if across.iter().all(|cell| matches!(cell, Cell::Whole(_))) {
        across.sort_by_key(|cell| match cell {
            Cell::Whole(whole) => *whole,
            _ => 0,
        });
    }
    // One that no row names has nothing in it.
    let mut shares = vec![vec![None; across.len()]; names.len()];
    for row in &table.0.rows {
        let name = table.text(row, "name")?;
        let column = table.cell(row, "across");
        let places = (
            names.iter().position(|one| *one == name),
            across.iter().position(|one| *one == column),
        );
        let (Some(name), Some(column)) = places else {
            continue;
        };
        let value = table.amount(row, "value")?;
        if shares[name][column].replace(value).is_some() {
            return Err(Sentence::new(
                "The same name comes twice in one column. Group by name and across.",
            ));
        }
    }
    let all = shares.iter().flatten().flatten().copied();
    let most = all.fold(0.0, f64::max);
    let share = |value: Option<f64>| match value {
        Some(value) if most > 0.0 => value / most,
        _ => 0.0,
    };
    let columns = across
        .into_iter()
        .map(|cell| words_of(cell).ok_or_else(|| Sentence::new("across is empty in some rows.")));
    Ok(Drawing::Heat {
        columns: columns.collect::<Made<_>>()?,
        rows: names
            .into_iter()
            .zip(shares)
            .map(|(name, shares)| HeatRow {
                name,
                shares: shares.into_iter().map(share).collect(),
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(words: &str) -> Cell {
        Cell::Text(words.to_owned())
    }

    fn answer(columns: &[&str], rows: Vec<Vec<Cell>>) -> Answer {
        Answer {
            columns: columns.iter().map(|name| (*name).to_owned()).collect(),
            rows,
            cut: None,
        }
    }

    #[test]
    fn a_heat_map_goes_over_time_and_up_to_its_highest_value() {
        let at = |minute: i64| Cell::At(Timestamp::from_millis(minute * 60_000));
        let rows = vec![
            vec![text("Login"), at(2), Cell::Whole(4)],
            vec![text("Pay"), at(1), Cell::Whole(1)],
            vec![text("Login"), at(1), Cell::Whole(2)],
        ];
        let drawn = drawing_of(
            DrawingKind::Heat,
            answer(&["name", "across", "value"], rows),
        );
        let row = |name: &str, shares| HeatRow {
            name: name.to_owned(),
            shares,
        };
        assert_eq!(
            drawn,
            Ok(Drawing::Heat {
                columns: ["1970-01-01T00:01:00Z", "1970-01-01T00:02:00Z"]
                    .map(str::to_owned)
                    .into(),
                rows: vec![row("Login", vec![0.5, 1.0]), row("Pay", vec![0.25, 0.0])],
            })
        );
    }

    #[test]
    fn what_would_mislead_is_not_drawn() {
        let at = Cell::At(Timestamp::from_millis(1));
        let twice = vec![
            vec![at.clone(), Cell::Whole(1)],
            vec![at.clone(), Cell::Whole(2)],
        ];
        assert!(drawing_of(DrawingKind::Curve, answer(&["at", "value"], twice)).is_err());
        let nothing = vec![vec![at.clone(), Cell::Nothing]];
        assert!(drawing_of(DrawingKind::Curve, answer(&["at", "value"], nothing)).is_err());
        let mut cut = answer(&["at", "value"], vec![vec![at, Cell::Whole(1)]]);
        cut.cut = Some(redthread_analysis::Cut::Rows);
        assert!(drawing_of(DrawingKind::Curve, cut).is_err());
        assert!(check_columns(DrawingKind::Bars, &["name", "values"]).is_err());
        assert!(check_columns(DrawingKind::Bars, &["value", "name", "red"]).is_ok());
    }

    #[test]
    fn a_small_number_stays_what_it_is() {
        let numbers = [0.001_234_56, 12.3, 1234.56, 100.0, 0.05, -2.5];
        let shown = ["0.001235", "12.3", "1235", "100", "0.05", "-2.5"];
        assert_eq!(numbers.map(rounded), shown);
    }
}

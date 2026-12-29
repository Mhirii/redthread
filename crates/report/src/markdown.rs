//! A report as one Markdown file, without charts, IDs or links.

use crate::words::{Words, fill};
use crate::{Cell, Part, Place, Report, Section, Table};

pub fn markdown(report: &Report, is_internal: bool, words: &Words) -> String {
    let mut parts = vec![format!("# {}", line(&report.title))];
    let mut about = text(&report.about);
    if is_internal {
        about = format!("{about} **{}.**", line(&words.report.version));
    }
    parts.push(about);
    let mut now = None;
    let mut number = 0;
    for section in &report.sections {
        let part = section.place.part();
        if now != Some(part) {
            now = Some(part);
            number = 0;
            parts.push(format!("## {}", line(heading(part, words))));
        }
        number += 1;
        parts.extend(blocks(section, number, words));
    }
    parts.join("\n\n") + "\n"
}

pub(crate) fn heading(part: Part, words: &Words) -> &str {
    let names = &words.report.parts;
    match part {
        Part::Summary => &names.summary,
        Part::HowWeTested => &names.how,
        Part::Results => &names.results,
        Part::Findings => &names.findings,
        Part::Recommendations => &names.fixes,
    }
}

fn blocks(section: &Section, number: usize, words: &Words) -> Vec<String> {
    let title = line(&section.heading);
    let heading = match &section.place {
        Place::Summary | Place::HowWeTested => None,
        Place::Results { scenario: None, .. } => Some(format!("### {title}")),
        Place::Results { .. } => Some(format!("#### {title}")),
        Place::Finding { .. } | Place::Recommendation { .. } => {
            let number = number.to_string();
            let values = [("number", number.as_str()), ("title", &title)];
            Some(format!("### {}", fill(&words.report.numbered, &values)))
        }
    };
    let sentences = section.sentences.iter().map(|it| text(&it.text));
    let sentences = sentences.filter(|it| !it.is_empty());
    let tables = section.tables.iter().flat_map(|it| {
        let note = it.note.as_deref().map(text);
        [table(it)].into_iter().chain(note)
    });
    heading.into_iter().chain(sentences).chain(tables).collect()
}

fn table(table: &Table) -> String {
    let row = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let head = table.columns.iter().map(|it| line(&it.name)).collect();
    let sides = table.columns.iter();
    let sides = sides.map(|it| if it.is_number { "---:" } else { "---" }.to_owned());
    let cell = |cell: &Cell| {
        let text = line(&cell.text);
        if cell.is_over && !text.is_empty() {
            format!("**{text}**")
        } else {
            text
        }
    };
    let rows = table.rows.iter();
    let rows = rows.map(|cells| row(cells.iter().map(cell).collect()));
    let lines: Vec<String> = [row(head), row(sides.collect())]
        .into_iter()
        .chain(rows)
        .collect();
    lines.join("\n")
}

/// Lines stay lines, and an empty one starts a new paragraph.
fn text(written: &str) -> String {
    let mut text = String::new();
    let mut is_new = true;
    for one in written.lines().map(line) {
        if one.is_empty() {
            is_new = true;
            continue;
        }
        if !text.is_empty() {
            // Two spaces at the end of a line are a line break.
            text.push_str(if is_new { "\n\n" } else { "  \n" });
        }
        text.push_str(&one);
        is_new = false;
    }
    text
}

/// On one line, with nothing in it that Markdown would take for its own. An address is no link.
fn line(written: &str) -> String {
    let words: Vec<&str> = written
        .split(|c: char| c.is_whitespace() || c.is_control())
        .collect();
    let words: Vec<&str> = words.into_iter().filter(|it| !it.is_empty()).collect();
    let plain = words.join(" ");
    let mut text = String::new();
    let digits = plain.chars().take_while(char::is_ascii_digit).count();
    for (at, c) in plain.char_indices() {
        let rest = &plain[at + c.len_utf8()..];
        let is_special = match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '~' | '&' | '$' | '#' => true,
            '!' => rest.starts_with('['),
            // The start of a list or a line under a heading.
            '-' | '+' | '=' => at == 0,
            '.' | ')' if digits > 0 && at == digits => rest.is_empty() || rest.starts_with(' '),
            ':' => rest.starts_with("//"),
            '.' => plain[..at].to_ascii_lowercase().ends_with("www"),
            '@' => true,
            _ => false,
        };
        if is_special {
            text.push('\\');
        }
        text.push(c);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{line, text};

    #[test]
    fn nothing_that_was_typed_becomes_markdown() {
        for (written, escaped) in [
            ("Get product ${id}", r"Get product \${id}"),
            ("a_b *c* `d` ~e~", r"a\_b \*c\* \`d\` \~e\~"),
            ("<img src=x> &lt;", r"\<img src=x\> \&lt;"),
            ("[x](https://a.example)", r"\[x\](https\://a.example)"),
            ("![x](y)", r"\!\[x\](y)"),
            (
                "see www.a.example, or a@b.example",
                r"see www\.a.example, or a\@b.example",
            ),
            ("a | b", r"a \| b"),
            ("# 1", r"\# 1"),
            ("- a", r"\- a"),
            ("a - b", "a - b"),
            ("12. a", r"12\. a"),
            ("1.5 s", "1.5 s"),
            ("===", r"\==="),
            ("  a\t b\nc ", "a b c"),
        ] {
            assert_eq!(line(written), escaped);
        }
        assert_eq!(text("a\n- b\n\n\n    c\n"), "a  \n\\- b\n\nc");
    }
}

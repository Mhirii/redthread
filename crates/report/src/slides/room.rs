//! How much room text takes, counted by its characters. Nothing measures a typeface here, so it
//! counts a bit too much rather than too little.

use std::ops::Range;

/// In hundredths of the size of the letters, for Arial.
fn width(c: char) -> u64 {
    match c {
        ' ' | 'i' | 'j' | 'l' | 'f' | 't' | 'I' | '.' | ',' | ':' | ';' | '!' | '|' | '\''
        | '/' => 30,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 92,
        'A'..='Z' => 72,
        c if u32::from(c) >= 0x1100 => 105,
        _ => 57,
    }
}

/// The lines of a text in a field of this width, both in points. A word that is too long is cut.
pub(super) fn wrap(text: &str, size: u32, field: u32) -> Vec<Range<usize>> {
    let room = u64::from(field) * 100 / u64::from(size);
    let mut lines = Vec::new();
    let (mut start, mut used) = (0, 0);
    // Where the line can break, and how much of it comes after.
    let (mut gap, mut since) = (None, 0);
    for (at, c) in text.char_indices() {
        let own = width(c);
        if used + own > room && at > start && c != ' ' {
            let end = gap.filter(|it| *it > start);
            lines.push(start..end.unwrap_or(at));
            used = if end.is_some() { since } else { 0 };
            start = end.unwrap_or(at);
            (gap, since) = (None, used);
        }
        used += own;
        since += own;
        if c == ' ' {
            (gap, since) = (Some(at + 1), 0);
        }
    }
    lines.push(start..text.len());
    lines
}

/// No more than so many lines, with dots where something is missing.
pub(super) fn cut(text: &str, size: u32, field: u32, most: usize) -> String {
    let lines = wrap(text, size, field);
    if lines.len() <= most {
        return text.to_owned();
    }
    let end = lines[..most].last().map_or(0, |it| it.end);
    let mut short = text[..end].trim_end().to_owned();
    for _ in 0..3 {
        short.pop();
    }
    short + "…"
}

#[cfg(test)]
mod tests {
    use super::{cut, wrap};

    #[test]
    fn lines_break_between_words_and_lose_nothing() {
        let text = "Every login waits for a connection and gives up";
        let lines = wrap(text, 10, 100);
        let lines: Vec<&str> = lines.into_iter().map(|it| &text[it]).collect();
        assert!(lines.len() > 2);
        assert_eq!(lines.concat(), text);
        assert!(lines[..lines.len() - 1].iter().all(|it| it.ends_with(' ')));

        let word = "é".repeat(100);
        let lines = wrap(&word, 10, 100);
        assert!(lines.len() > 5);
        assert_eq!(wrap("", 10, 100).len(), 1);
        assert!(cut(&word, 10, 100, 2).chars().count() < 36);
        assert_eq!(cut("short", 10, 100, 1), "short");
    }
}

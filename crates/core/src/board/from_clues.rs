//! What stands out in a run, as a possible cause of the symptom at its time.

use super::Confidence;
use super::hypotheses::{ClueWords, Guess, GuessWords, seconds};
use super::incidents::{NAME_IN_TITLE, Script, shorten};
use crate::{Clue, Millis, Seen, SharedBy, TimeWindow};

/// Nothing for a clue that names no cause, such as users with other test data.
pub(super) fn from_clue(script: &Script<'_>, clue: &Clue, words: &ClueWords) -> Option<Guess> {
    let guess = |words: &GuessWords, values: &[(&str, String)], sure| {
        // A name can hold what looks like a place for another value, so names come last.
        let seen = (values.iter()).fold(words.seen.clone(), |line, (name, value)| {
            line.replace(&format!("{{{name}}}"), value)
        });
        Some(Guess {
            title: words.title.clone(),
            seen,
            settles: words.settles.clone(),
            sure,
        })
    };
    match &clue.seen {
        Seen::HiddenLimit {
            throughput,
            users,
            most_users,
        } => {
            let values = [
                ("count", per_second(*throughput)),
                ("users", users.to_string()),
                ("most", most_users.to_string()),
            ];
            guess(&words.limit, &values, Confidence::Low)
        }
        Seen::Shared {
            by,
            among_them,
            among_all,
            ..
        } => {
            let place = match by {
                SharedBy::LoadGenerator { name } => shorten(name, NAME_IN_TITLE),
                SharedBy::File { number } => words.file.replace("{number}", &number.to_string()),
                SharedBy::Recorded { .. } | SharedBy::Users { .. } => return None,
            };
            let percent = |ratio: u32| (ratio / 10_000).to_string();
            let values = [
                ("share", percent(among_them.millionths())),
                ("all", percent(among_all.millionths())),
                ("name", place),
            ];
            guess(&words.generator, &values, Confidence::Medium)
        }
        Seen::Rhythm {
            shortest,
            longest,
            times,
            ..
        } => {
            let middle = Millis(shortest.0.midpoint(longest.0));
            let values = [("times", times.to_string()), ("seconds", seconds(middle))];
            guess(&words.job, &values, Confidence::Medium)
        }
        Seen::FailureRhythm {
            of,
            shortest,
            longest,
            at,
            ..
        } => {
            let minutes = Millis(shortest.0.midpoint(longest.0) / 60);
            let values = [
                ("times", at.len().to_string()),
                // With one digit after the point, like seconds.
                ("minutes", seconds(minutes)),
                ("name", script.subject_name(of)),
            ];
            guess(&words.regular_failures, &values, Confidence::Medium)
        }
        Seen::Drift { of, from, to, .. } => {
            let values = [
                ("from", from.0.to_string()),
                ("to", to.0.to_string()),
                ("name", shorten(script.name(of), NAME_IN_TITLE)),
            ];
            guess(&words.fills, &values, Confidence::Low)
        }
    }
}

/// With one digit after the point when it is small.
fn per_second(thousandths: u64) -> String {
    let count = thousandths as f64 / 1_000.0;
    if count < 10.0 {
        format!("{count:.1}")
    } else {
        format!("{count:.0}")
    }
}

/// How long both are at the same time, in milliseconds. `None` when they aren't.
pub(super) fn overlap(one: TimeWindow, other: TimeWindow) -> Option<i64> {
    let start = one.start().max(other.start());
    let end = one.end().min(other.end());
    let both = end.as_millis() - start.as_millis();
    (both > 0).then_some(both)
}

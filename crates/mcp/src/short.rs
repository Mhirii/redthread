//! Keeps an answer small enough to read, and says what it left out.

use serde_json::{Value, json};

/// Of one answer without `full`.
pub(crate) const MOST_BYTES: usize = 40_000;
/// For `left_out`, the hint, and what stands around the lists.
const RESERVE: usize = 1_000;

const HINT: &str = "This answer was too long, so the ends of some lists are missing. left_out \
                    counts them. Call again with full for everything.";

/// Takes from the ends of these lists until the answer is short enough. The first list goes first.
/// Each is a field of the answer, or a field of a field with a dot between.
pub(crate) fn shorten(answer: &mut Value, lists: &[&str]) {
    let size = answer.to_string().len();
    let mut over = size.saturating_sub(MOST_BYTES);
    if over == 0 {
        return;
    }
    over += RESERVE;
    let mut left_out = json!({});
    for path in lists {
        let pointer = format!("/{}", path.replace('.', "/"));
        let Some(Value::Array(items)) = answer.pointer_mut(&pointer) else {
            continue;
        };
        let mut count = 0;
        while over > 0
            && let Some(last) = items.pop()
        {
            // With its comma.
            over = over.saturating_sub(last.to_string().len() + 1);
            count += 1;
        }
        if count > 0 {
            left_out[*path] = json!(count);
        }
    }
    answer["left_out"] = left_out;
    let before = answer["hint"].as_str().map(|hint| format!("{hint} "));
    answer["hint"] = json!(format!("{}{HINT}", before.unwrap_or_default()));
}

/// The same for a list inside each item of a list, down to so many. The item says how many there
/// are.
pub(crate) fn shorten_each(answer: &mut Value, list: &str, inner: &str, most: usize) {
    if answer.to_string().len() <= MOST_BYTES {
        return;
    }
    let pointer = format!("/{}", list.replace('.', "/"));
    let items = answer.pointer_mut(&pointer).and_then(Value::as_array_mut);
    for item in items.into_iter().flatten() {
        let Some(Value::Array(found)) = item.get_mut(inner) else {
            continue;
        };
        let all = found.len();
        found.truncate(most);
        item[format!("all_{inner}")] = json!(all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_answer_loses_the_ends_of_its_lists_and_says_so() {
        let row = json!({ "name": "x".repeat(400) });
        let mut answer = json!({
            "run": 1, "less": vec![row.clone(); 20], "inside": { "more": vec![row; 200] },
        });
        shorten(&mut answer, &["less", "inside.more"]);
        assert!(answer.to_string().len() <= MOST_BYTES);
        assert_eq!(answer["left_out"]["less"], 20);
        let kept = answer["inside"]["more"].as_array().unwrap().len();
        assert_eq!(answer["left_out"]["inside.more"], 200 - kept);
        assert!(kept > 80, "{kept}");
        assert!(answer["hint"].as_str().unwrap().contains("full"));
    }

    #[test]
    fn a_short_answer_stays_as_it_is() {
        let mut answer = json!({ "less": [1, 2, 3], "items": [{ "inner": [1, 2, 3] }] });
        let before = answer.clone();
        shorten(&mut answer, &["less"]);
        shorten_each(&mut answer, "items", "inner", 1);
        assert_eq!(answer, before);
    }
}

//! Any script and any results give an answer that holds together.

mod common;

use std::collections::HashMap;
use std::io::Cursor;

use common::{Line, code, csv, element, get, group, jmx, regex, text};
use proptest::prelude::*;
use redthread_ingest::jtl::{self, Settings};
use redthread_script::{Checker, Dependencies, Match, Matcher, Script};

const CLASSES: [&str; 9] = [
    "GenericController",
    "IfController",
    "OnceOnlyController",
    "LoopController",
    "WhileController",
    "RandomOrderController",
    "RandomController",
    "TransactionController",
    "SomeController",
];
const VARIABLES: [&str; 3] = ["x", "y", "z"];

/// Reads the bytes as a tree: some open a controller, some close it, the rest are requests.
fn children(bytes: &mut impl Iterator<Item = u8>, names: &mut usize) -> Vec<String> {
    let mut found = Vec::new();
    while let Some(byte) = bytes.next() {
        let pick = usize::from(byte / 8);
        match byte % 8 {
            0 => return found,
            1 | 2 => {
                let class = CLASSES[pick % CLASSES.len()];
                let loops = text("LoopController.loops", &(pick % 4).to_string());
                *names += 1;
                let name = format!("C{names}");
                let inside = children(bytes, names);
                found.push(element(class, &name, &loops, &inside));
            }
            kind => {
                *names += 1;
                let name = format!("R{}", *names % 12);
                let (reads, sets) = (VARIABLES[pick % 3], VARIABLES[(pick / 3) % 3]);
                let keeps = [("RegexExtractor.default", "")];
                let attached = match kind {
                    3 => vec![regex(sets, &[])],
                    4 => vec![regex(sets, &keeps)],
                    5 => vec![code(
                        "JSR223PreProcessor",
                        &format!("vars.put('{sets}', vars.get('{reads}'))"),
                    )],
                    _ => Vec::new(),
                };
                found.push(get(&name, &format!("/${{{reads}}}"), &attached));
            }
        }
    }
    found
}

proptest! {
    #[test]
    fn iterations_and_counts_hold_together(
        tree in prop::collection::vec(any::<u8>(), 1..60),
        rows in prop::collection::vec((0..14_usize, any::<bool>(), 0..3_u8), 0..120),
        next_loop in any::<bool>(),
    ) {
        let inside = children(&mut tree.into_iter(), &mut 0);
        let action = if next_loop { "startnextloop" } else { "continue" };
        let own = text("ThreadGroup.on_sample_error", action);
        let plan = [element("ThreadGroup", "G", &own, &inside)];
        let script = Script::new(&jmx(&plan), &[]).expect("followed");
        let dependencies = Dependencies::new(&script);
        for one in &dependencies.list {
            prop_assert_ne!(one.from, one.to);
        }

        let labels: Vec<(String, String)> = rows
            .iter()
            .map(|(name, _, thread)| (format!("R{name}"), format!("G 1-{thread}")))
            .collect();
        let lines: Vec<Line> = labels
            .iter()
            .zip(0_i64..)
            .map(|((label, thread), at)| (at, 1, label.as_str(), thread.as_str()))
            .collect();
        let mut results = String::new();
        for (at, line) in csv(&lines).lines().enumerate() {
            let failed = at > 0 && rows[at - 1].1;
            results += if failed { line.trim_end_matches("true") } else { line };
            results += if failed { "false\n" } else { "\n" };
        }

        let mut matcher = Matcher::new(&script);
        let mut checker = Checker::new(&script, &dependencies);
        let mut number = 0;
        let mut placed: Vec<(u64, u64)> = Vec::new();
        let mut runs: HashMap<_, u64> = HashMap::new();
        let mut answer = |checker: &mut Checker, row, answer| {
            if let Match::Matched(id) | Match::Guessed(id) = answer {
                *runs.entry(id).or_default() += 1;
            }
            checker.answer(row, answer, &mut |one| placed.push((one.row, one.iteration)));
        };
        jtl::read(Cursor::new(&results), &Settings::default(), |row| {
            checker.row(number, row);
            matcher.row(number, row, &mut |row, found| answer(&mut checker, row, found));
            number += 1;
        })
        .expect("read");
        let totals = matcher.finish(&mut |row, found| answer(&mut checker, row, found));
        let checked = checker.finish(&totals.hidden);

        // In each thread, in the order of the file, iterations start at 1 and only go up.
        let mut last: HashMap<&str, (u64, u64)> = HashMap::new();
        for (row, iteration) in &placed {
            let thread = labels[usize::try_from(*row).expect("small")].1.as_str();
            let before = last.insert(thread, (*row, *iteration));
            match before {
                None => prop_assert_eq!(*iteration, 1),
                Some((earlier, before)) => {
                    prop_assert!(earlier < *row);
                    prop_assert!(before <= *iteration && *iteration <= before + 1);
                }
            }
        }
        prop_assert_eq!(placed.len() as u64, totals.matched + totals.guessed);
        for (one, check) in dependencies.list.iter().zip(&checked.checks) {
            let cases = check.after_failure.runs + check.after_success.runs;
            prop_assert!(cases <= runs.get(&one.to).copied().unwrap_or(0));
            prop_assert!(check.after_failure.failed <= check.after_failure.runs);
            prop_assert!(check.after_success.failed <= check.after_success.runs);
        }
        prop_assert!(checked.skipped.iter().all(|one| next_loop && one.times > 0));
    }

    #[test]
    fn any_text_in_any_place_gives_a_result(
        parts in prop::collection::vec(prop::sample::select(vec![
            "\"", "'", "`", "/", "$", "{", "}", "${", "${__", "\\", "é", "\n", "vars", ".", "put",
            "get", "(", ")", ",", "\"\"\"", "'''", "$/", "/$", "/*", "*/", "//", "#", " ", "a",
            "if", "variables", "groovy", "ids_1", ":",
        ]), 0..40),
    ) {
        let any = parts.concat();
        let children = [
            code("JSR223Sampler", &any),
            get("A", &any, &[regex(&any, &[]), code("JSR223PostProcessor", &any)]),
            element("ForeachController", "E", &text("ForeachController.inputVal", &any), &[]),
        ];
        let script = Script::new(&jmx(&[group("G", &children)]), &[]).expect("followed");
        Dependencies::new(&script);
    }
}

//! The list of dependencies written by hand, against what JMeter really did.

use std::collections::{BTreeMap, BTreeSet};

use redthread_testgen::samples::{
    DEPENDENCIES, DEPENDENCIES_RESULTS, DEPENDENCIES_SCRIPT, WITHOUT_SOURCE,
};

/// How often each request ran and failed.
fn requests() -> BTreeMap<String, (u64, u64)> {
    let mut found: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut reader = csv::Reader::from_reader(DEPENDENCIES_RESULTS);
    for record in reader.records() {
        let record = record.expect("record");
        let (name, _) = record[2].split_once(" #").expect("an iteration");
        let counts = found.entry(name.to_owned()).or_default();
        counts.0 += 1;
        counts.1 += u64::from(&record[7] != "true");
    }
    found
}

#[test]
fn what_fails_without_its_value_is_in_the_list() {
    let requests = requests();
    let listed: BTreeSet<&str> = DEPENDENCIES
        .iter()
        .flat_map(|needs| [needs.from, needs.to])
        .chain(WITHOUT_SOURCE.iter().map(|(reader, _)| *reader))
        .collect();
    for name in &listed {
        assert!(requests.contains_key(*name), "{name} never ran");
    }
    let others: BTreeMap<&str, u64> = requests
        .iter()
        .filter(|(name, _)| !listed.contains(name.as_str()))
        .map(|(name, (_, failed))| (name.as_str(), *failed))
        .collect();
    // The first one's value is replaced before anything reads it. The second one has a header of
    // its own, which wins over the one with the token.
    let expected = BTreeMap::from([
        ("Set later", 6),
        ("Shared first", 6),
        ("Read own header", 0),
    ]);
    assert_eq!(others, expected);
}

#[test]
fn the_script_ran_as_long_as_it_says() {
    let script = std::str::from_utf8(DEPENDENCIES_SCRIPT).expect("text");
    let loops = |count: u64| {
        let text = format!("<stringProp name=\"LoopController.loops\">{count}</stringProp>");
        script.matches(&text).count()
    };
    assert_eq!(script.matches("LoopController.loops").count(), 6);
    assert_eq!((loops(12), loops(2)), (5, 1));
    let requests = requests();
    assert_eq!(requests["Get JSON"], (12, 6));
    assert_eq!(requests["Read in loop"].0, 24);
    // One thread's login works at once, the other's never does.
    assert_eq!(requests["Log in once"], (2, 1));
    assert_eq!(requests["Read once"], (24, 12));
    // After an error the next loop starts, and there JMeter tries the login again.
    assert_eq!(requests["Log in once per loop"], (13, 12));
    assert_eq!(requests["Read loop once"], (12, 0));
}

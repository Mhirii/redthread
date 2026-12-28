//! Which of the scripts of a run JMeter started.

use std::collections::HashSet;

use redthread_ingest::jmx::Jmx;

use crate::structure::included_files;

/// The position of the only one that no other script includes. Otherwise those that JMeter could
/// have started, by the names of their files.
pub fn main_script(scripts: &[(&str, &Jmx)]) -> Result<usize, Vec<usize>> {
    let included: Vec<HashSet<String>> = scripts
        .iter()
        .map(|(_, jmx)| {
            let names = included_files(jmx);
            names.iter().map(|name| name.to_lowercase()).collect()
        })
        .collect();
    let free: Vec<usize> = (0..scripts.len())
        .filter(|at| {
            let name = unpacked(scripts[*at].0).to_lowercase();
            let by_other =
                |(other, names): (usize, &HashSet<String>)| other != *at && names.contains(&name);
            !included.iter().enumerate().any(by_other)
        })
        .collect();
    match *free {
        [only] => Ok(only),
        // In a circle, nobody is free.
        [] => Err((0..scripts.len()).collect()),
        _ => Err(free),
    }
}

/// A script calls the file by the name it has without its packing.
pub fn unpacked(name: &str) -> &str {
    let end = name.len().saturating_sub(4);
    match name.get(end..) {
        Some(ending) if ending.eq_ignore_ascii_case(".zip") => &name[..end],
        _ if name.to_ascii_lowercase().ends_with(".gz") => &name[..name.len() - 3],
        _ => name,
    }
}

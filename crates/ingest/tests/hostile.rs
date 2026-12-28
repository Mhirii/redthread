//! Files made to hurt a parser must be refused, each for its own reason, without quoting them.

use std::io::Cursor;
use std::time::{Duration, Instant};

use redthread_ingest::{Error, Limits, jmx, jtl};
use redthread_testgen::hostile::{Refusal, Target, files};

fn refusal(error: &Error) -> Option<Refusal> {
    Some(match error {
        Error::Empty => Refusal::Empty,
        Error::NotText => Refusal::NotText,
        Error::DamagedArchive => Refusal::DamagedArchive,
        Error::ArchiveFiles(_) => Refusal::ArchiveFiles,
        Error::ArchiveKind => Refusal::ArchiveKind,
        Error::TooLarge { .. } => Refusal::TooLarge,
        Error::Doctype { .. } => Refusal::Doctype,
        Error::TooDeep { .. } => Refusal::TooDeep,
        Error::ValueTooLong { .. } => Refusal::ValueTooLong,
        Error::BrokenXml { .. } => Refusal::BrokenXml,
        Error::NotAJmx { .. } => Refusal::NotAJmx,
        Error::NotAJtl { .. } => Refusal::NotAJtl,
        _ => return None,
    })
}

#[test]
fn every_hostile_file_is_refused_for_its_own_reason() {
    let mut wrong = Vec::new();
    for file in files().unwrap() {
        let input = Cursor::new(&file.bytes);
        let started = Instant::now();
        let error = match file.target {
            Target::Jmx => jmx::read(input, &Limits::JMX).err(),
            Target::Jtl => jtl::read(input, &jtl::Settings::default(), |_| ()).err(),
        };
        let took = started.elapsed();
        if error.as_ref().and_then(refusal) != Some(file.refusal) {
            wrong.push(format!("{}: {error:?}", file.name));
        }
        if took > Duration::from_secs(10) {
            wrong.push(format!("{}: took {took:?}", file.name));
        }
        let message = error.map(|error| error.to_string()).unwrap_or_default();
        for quoted in ["attacker", "passwd", "Sign in", "notes", "xxxx"] {
            assert!(!message.contains(quoted), "{}: {message}", file.name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

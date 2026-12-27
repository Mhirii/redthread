//! Synthetic JMX, JTL and metrics with known faults.

use std::io;
use std::path::{Path, PathBuf};

use jiff::{SignedDuration, Timestamp};

pub mod expected;
mod jmx;
mod output;
mod random;
mod script;
mod simulate;

/// Every run starts at this time.
const RUN_START: &str = "2026-03-03T09:00:00Z";
const RUN_LENGTH: SignedDuration = SignedDuration::from_mins(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Scenario {
    /// Nothing fails.
    CleanRun,
    /// Login fails for some threads, and the requests using its token return 401.
    LoginCascade,
}

/// The four files of a generated run.
#[derive(Debug, PartialEq, Eq)]
pub struct Dataset {
    pub script: Vec<u8>,
    pub results: Vec<u8>,
    pub metrics: Vec<u8>,
    pub expected: &'static str,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("can't write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    Time(#[from] jiff::Error),
}

/// The same scenario and seed always give the same bytes.
pub fn generate(scenario: Scenario, seed: u64) -> Result<Dataset, Error> {
    let begin: Timestamp = RUN_START.parse()?;
    let end = begin.checked_add(RUN_LENGTH)?;
    let (fault, expected) = match scenario {
        Scenario::CleanRun => (None, include_str!("../expected/clean-run.json")),
        Scenario::LoginCascade => (
            Some(simulate::LoginFault {
                threads: 12,
                from: begin.checked_add(SignedDuration::from_mins(10))?,
                until: begin.checked_add(SignedDuration::from_mins(13))?,
            }),
            include_str!("../expected/login-cascade.json"),
        ),
    };
    let groups = script::thread_groups();
    let run = simulate::run(&groups, begin, seed, fault.as_ref())?;
    Ok(Dataset {
        script: jmx::write(&groups)?,
        results: output::jtl(&groups, &run, end)?,
        metrics: output::metrics(&run, begin, end, seed)?,
        expected,
    })
}

impl Dataset {
    /// Writes `script.jmx`, `results.jtl`, `metrics.csv` and `expected.json`, creating the
    /// folder if needed.
    pub fn write_to(&self, folder: &Path) -> Result<(), Error> {
        let at = |path: &Path| {
            let path = path.to_owned();
            move |source| Error::Write { path, source }
        };
        std::fs::create_dir_all(folder).map_err(at(folder))?;
        for (name, content) in [
            ("script.jmx", self.script.as_slice()),
            ("results.jtl", &self.results),
            ("metrics.csv", &self.metrics),
            ("expected.json", self.expected.as_bytes()),
        ] {
            let path = folder.join(name);
            std::fs::write(&path, content).map_err(at(&path))?;
        }
        Ok(())
    }
}

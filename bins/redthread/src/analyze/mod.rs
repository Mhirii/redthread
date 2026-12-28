//! Reads the files of a campaign and prints what they show.

mod files;
mod print;

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use redthread_analysis::{DefaultMethod, FileRead, Resources, Run, RunWriter, SlaError, read_slas};
use redthread_core::{Phases, SlaVerdicts, Slas, TimeWindow};
use redthread_ingest::jtl::{self, Settings};
use redthread_script::{Dependencies, Script};

use crate::config::{AnalyzeConfig, DateOrder, RowTime};
use files::RunFiles;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "limits are required, because a verdict against invented ones means nothing. Write them into a YAML file and give it with --slas. `redthread analyze --help` shows one"
    )]
    NoLimits,
    #[error("{0} can't be used for the limits: {1}")]
    Slas(PathBuf, SlaError),
    #[error("can't open {0}: {1}")]
    Open(PathBuf, io::Error),
    #[error(
        "{0} holds no results. Give a folder with .jtl files, or with a folder for each run. Files with another ending, such as .csv, can be named with --run"
    )]
    NoResults(PathBuf),
    #[error("--run {0} names no results. Add its .jtl files")]
    NamedWithoutResults(String),
    #[error(
        "{0} and {1} are the same results, so every request would count twice. Remove one, or name the others with --run"
    )]
    SameResults(PathBuf, PathBuf),
    #[error(
        "the run {0} has no script. Put its .jmx file next to its results, or name it in --run"
    )]
    NoScript(String),
    #[error(
        "the run {0} has several scripts that JMeter could have started: {1}. Name only the files it used with --run"
    )]
    SeveralScripts(String, String),
    /// With what else to say about it.
    #[error("{0}: {1}{2}")]
    Read(PathBuf, redthread_ingest::Error, &'static str),
    #[error("{0}: {1}")]
    Script(PathBuf, redthread_script::Error),
    #[error("the run {0}: {1}")]
    Analysis(String, redthread_analysis::Error),
    #[error("can't write a temporary file: {0}")]
    Temporary(io::Error),
    #[error("can't print: {0}")]
    Print(io::Error),
}

/// What a run shows.
struct Findings<'a> {
    files: &'a RunFiles,
    script_file: PathBuf,
    script: Script,
    read: Vec<FileRead>,
    /// There is a time between them in which nothing ran.
    apart: bool,
    /// `None` without rows.
    span: Option<TimeWindow>,
    phases: Phases,
    verdicts: SlaVerdicts,
}

pub async fn analyze(config: AnalyzeConfig) -> Result<(), Error> {
    let slas = limits(config.slas.as_deref())?;
    let runs = files::runs(&config.folder, &config.runs)?;
    // First, so that nothing is printed when one of them can't be used.
    let scripts: Vec<_> = runs.iter().map(files::script).collect::<Result<_, _>>()?;
    let settings = settings(&config);
    let zone = config.timezone.unwrap_or(jiff::tz::TimeZone::UTC);
    for (run, script) in runs.iter().zip(scripts) {
        let findings = findings(run, script, &settings, &slas).await?;
        let text = print::text(&findings, &zone);
        io::stdout()
            .write_all(text.as_bytes())
            .map_err(Error::Print)?;
    }
    Ok(())
}

fn limits(path: Option<&Path>) -> Result<Slas, Error> {
    let path = path.ok_or(Error::NoLimits)?;
    let text = fs::read_to_string(path).map_err(|error| Error::Open(path.to_owned(), error))?;
    read_slas(&text).map_err(|error| Error::Slas(path.to_owned(), error))
}

fn settings(config: &AnalyzeConfig) -> Settings {
    Settings {
        zone: config.timezone.clone(),
        date_order: config.date_order.map(|order| match order {
            DateOrder::Year => jtl::DateOrder::YearFirst,
            DateOrder::Day => jtl::DateOrder::DayFirst,
            DateOrder::Month => jtl::DateOrder::MonthFirst,
        }),
        stamp: match config.row_time {
            RowTime::Start => jtl::Stamp::Start,
            RowTime::End => jtl::Stamp::End,
        },
        accept_broken: config.accept_broken,
        ..Settings::default()
    }
}

async fn findings<'a>(
    files: &'a RunFiles,
    (script, script_file): (Script, PathBuf),
    settings: &Settings,
    slas: &Slas,
) -> Result<Findings<'a>, Error> {
    let failed = |error| Error::Analysis(files.name.clone(), error);
    // Deleted at the end. The folder of the user stays as it is.
    let folder = tempfile::tempdir().map_err(Error::Temporary)?;
    let create = |name: &str| File::create(folder.path().join(name)).map_err(Error::Temporary);
    let dependencies = Dependencies::new(&script);
    let mut writer = RunWriter::new(&script, &dependencies, create("rows")?, create("needs")?)
        .map_err(failed)?;
    let mut read = Vec::new();
    for path in &files.results {
        let file = writer.add(files::open(path)?, settings);
        read.push(file.map_err(|error| match error {
            redthread_analysis::Error::Read(error) => {
                let flag = flag(&error);
                Error::Read(path.clone(), error, flag)
            }
            other => failed(other),
        })?);
    }
    writer.finish().map_err(failed)?;
    let rows = folder.path().join("rows");
    let resources = Resources::default();
    let run = Run::new(&script, &rows, folder.path(), &resources).await;
    let run = run.map_err(failed)?;
    let apart = run.has_a_gap_between_files().await.map_err(failed)?;
    let phases = run.phases(&script).await.map_err(failed)?;
    let verdicts = run.verdicts(&script, slas, &DefaultMethod, &phases.phases);
    let verdicts = verdicts.await.map_err(failed)?;
    Ok(Findings {
        files,
        script_file,
        read,
        apart,
        span: run.span(),
        phases,
        verdicts,
        script,
    })
}

/// The flag that solves an error.
fn flag(error: &redthread_ingest::Error) -> &'static str {
    match error {
        redthread_ingest::Error::AmbiguousDate { .. } => ", with --date-order",
        redthread_ingest::Error::TooManyBroken { .. } => ", with --accept-broken",
        _ => "",
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

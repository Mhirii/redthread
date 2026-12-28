//! Finds the files of each run.

use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use redthread_core::FileKind;
use redthread_ingest::Limits;
use redthread_ingest::jmx::{self, Jmx};
use redthread_script::{Script, main_script, unpacked};

use super::{Error, name_of};
use crate::config::NamedRun;

pub struct RunFiles {
    pub name: String,
    pub results: Vec<PathBuf>,
    pub scripts: Vec<PathBuf>,
}

/// The named ones, or the folder itself and each folder in it, where they hold results.
pub fn runs(folder: &Path, named: &[NamedRun]) -> Result<Vec<RunFiles>, Error> {
    let runs = if named.is_empty() {
        found(folder)?
    } else {
        named.iter().map(|run| from_names(folder, run)).collect()
    };
    for run in &runs {
        if run.results.is_empty() {
            return Err(Error::NamedWithoutResults(run.name.clone()));
        }
        for (at, one) in run.results.iter().enumerate() {
            for other in &run.results[..at] {
                if is_same(one, other)? {
                    return Err(Error::SameResults(other.clone(), one.clone()));
                }
            }
        }
    }
    Ok(runs)
}

/// Whether one is a copy of the other, or the same file packed.
fn is_same(one: &Path, other: &Path) -> Result<bool, Error> {
    let name = |path: &Path| path.with_file_name(unpacked(&name_of(path)));
    if name(one) == name(other) {
        return Ok(true);
    }
    let (mut one, mut other) = (BufReader::new(open(one)?), BufReader::new(open(other)?));
    let length = |file: &BufReader<File>| file.get_ref().metadata().map(|data| data.len()).ok();
    if length(&one) != length(&other) {
        return Ok(false);
    }
    loop {
        let (Ok(first), Ok(second)) = (one.fill_buf(), other.fill_buf()) else {
            // Reading them says what is wrong.
            return Ok(false);
        };
        let both = first.len().min(second.len());
        if first[..both] != second[..both] {
            return Ok(false);
        }
        if both == 0 {
            return Ok(true);
        }
        one.consume(both);
        other.consume(both);
    }
}

fn found(folder: &Path) -> Result<Vec<RunFiles>, Error> {
    let (files, folders) = entries(folder)?;
    let mut runs = vec![RunFiles::new(name_of(folder), files)];
    for one in folders {
        let (files, _) = entries(&one)?;
        let mut run = RunFiles::new(name_of(&one), files);
        if run.scripts.is_empty() {
            // Several runs of one script often share it.
            run.scripts.clone_from(&runs[0].scripts);
        }
        runs.push(run);
    }
    runs.retain(|run| !run.results.is_empty());
    if runs.is_empty() {
        return Err(Error::NoResults(folder.to_owned()));
    }
    Ok(runs)
}

impl RunFiles {
    fn new(name: String, files: Vec<PathBuf>) -> Self {
        let of = |kind| {
            let files = files.iter();
            let files = files.filter(move |file| FileKind::of(&name_of(file)) == Some(kind));
            files.cloned().collect()
        };
        Self {
            results: of(FileKind::Jtl),
            scripts: of(FileKind::Jmx),
            name,
        }
    }
}

/// Every named file that isn't a script holds results, whatever its ending.
fn from_names(folder: &Path, run: &NamedRun) -> RunFiles {
    let files = run.files.iter().map(|file| folder.join(file));
    let is_script = |file: &PathBuf| FileKind::of(&name_of(file)) == Some(FileKind::Jmx);
    let (scripts, results) = files.partition(is_script);
    RunFiles {
        name: run.name.clone(),
        results,
        scripts,
    }
}

/// The files and the folders in a folder, by name.
fn entries(folder: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), Error> {
    let unreadable = |error| Error::Open(folder.to_owned(), error);
    let mut all = Vec::new();
    for entry in fs::read_dir(folder).map_err(unreadable)? {
        all.push(entry.map_err(unreadable)?.path());
    }
    all.sort();
    Ok(all.into_iter().partition(|path| path.is_file()))
}

/// The script that JMeter started, with those it includes, and its file.
pub fn script(run: &RunFiles) -> Result<(Script, PathBuf), Error> {
    let mut scripts: Vec<(String, Jmx)> = Vec::new();
    for path in &run.scripts {
        let jmx = jmx::read(open(path)?, &Limits::JMX);
        let jmx = jmx.map_err(|error| Error::Read(path.clone(), error, ""))?;
        scripts.push((name_of(path), jmx));
    }
    if scripts.is_empty() {
        return Err(Error::NoScript(run.name.clone()));
    }
    let names: Vec<(&str, &Jmx)> = scripts
        .iter()
        .map(|(name, jmx)| (name.as_str(), jmx))
        .collect();
    let main = main_script(&names).map_err(|possible| {
        let names: Vec<&str> = possible.iter().map(|&at| names[at].0).collect();
        Error::SeveralScripts(run.name.clone(), names.join(", "))
    })?;
    let (_, jmx) = scripts.remove(main);
    let included: Vec<(String, Jmx)> = scripts
        .into_iter()
        .map(|(name, jmx)| (unpacked(&name).to_owned(), jmx))
        .collect();
    let path = run.scripts[main].clone();
    let script = Script::new(&jmx, &included);
    Ok((
        script.map_err(|error| Error::Script(path.clone(), error))?,
        path,
    ))
}

pub fn open(path: &Path) -> Result<File, Error> {
    File::open(path).map_err(|error| Error::Open(path.to_owned(), error))
}

/// Whether two runs used the same scripts, whatever the files are called.
pub fn same_scripts(one: &RunFiles, other: &RunFiles) -> Result<bool, Error> {
    let content = |run: &RunFiles| {
        let read =
            |path: &PathBuf| fs::read(path).map_err(|error| Error::Open(path.clone(), error));
        let mut content = run
            .scripts
            .iter()
            .map(read)
            .collect::<Result<Vec<_>, _>>()?;
        content.sort_unstable();
        Ok::<_, Error>(content)
    };
    Ok(content(one)? == content(other)?)
}

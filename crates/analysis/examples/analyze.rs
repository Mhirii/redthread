//! Does what the workers do between the last file read and the result, and prints how long it took,
//! for the benchmarks. It prints counts only.

use std::error::Error;
use std::fs::File;
use std::time::Instant;

use redthread_analysis::{DefaultMethod, Resources, Run, RunWriter, read_slas};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::{self, Settings};
use redthread_script::{Checker, Dependencies, Matcher, Script};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut paths = std::env::args_os().skip(1);
    let (Some(results), Some(plan)) = (paths.next(), paths.next()) else {
        return Err("give the path of a JTL and of its JMX".into());
    };
    let started = Instant::now();
    let script = Script::new(&jmx::read(File::open(plan)?, &Limits::JMX)?, &[])?;
    let slas = read_slas("default: { avg_ms: 500, p90_ms: 800, error_rate: 0.01 }")?;
    let folder = tempfile::tempdir()?;
    let path = |name: &str| folder.path().join(name);
    let dependencies = Dependencies::new(&script);
    match_only(&script, &dependencies, File::open(&results)?)?;
    let (rows, needs) = (File::create(path("rows"))?, File::create(path("needs"))?);
    let mut writer = RunWriter::new(&script, &dependencies, rows, needs)?;
    let files = [writer.add(File::open(results)?, &Settings::default())?];
    writer.finish()?;
    let run = Run::new(&script, &path("rows"), folder.path(), &Resources::default()).await?;
    let phases = run.phases(&script).await?.phases;
    let verdicts = run.verdicts(&script, &slas, &DefaultMethod, &phases, &[]);
    let verdicts = verdicts.await?;
    let needs = path("needs");
    let cascades = run.cascades(&script, &dependencies, &needs, &files).await?;
    let detected = run.incidents(&script, &slas, &phases, &cascades, &verdicts);
    let detected = detected.await?;
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{seconds:.3} s for {} rows, {} phases and {} incidents",
        files[0].summary.rows,
        phases.len(),
        detected.incidents.len()
    );
    Ok(())
}

/// The matching job, whose answer the analysis waits for.
fn match_only(
    script: &Script,
    dependencies: &Dependencies,
    results: File,
) -> Result<(), Box<dyn Error>> {
    let mut matcher = Matcher::new(script);
    let mut checker = Checker::new(script, dependencies);
    let mut number = 0;
    jtl::read(results, &Settings::default(), |row| {
        checker.row(number, row);
        matcher.row(number, row, &mut |row, answer| {
            checker.answer(row, answer, &mut |_| {});
        });
        number += 1;
    })?;
    let labels = matcher.finish(&mut |row, answer| checker.answer(row, answer, &mut |_| {}));
    checker.finish(&labels.hidden);
    Ok(())
}

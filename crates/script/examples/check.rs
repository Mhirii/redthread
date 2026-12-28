//! Compares one JTL with the dependencies of its JMX and prints how long it took, for the
//! benchmarks. It prints counts only.

use std::error::Error;
use std::fs::File;
use std::time::Instant;

use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::{self, Settings};
use redthread_script::{Checker, Dependencies, Matcher, Script};

fn main() -> Result<(), Box<dyn Error>> {
    let mut paths = std::env::args_os().skip(1);
    let (Some(results), Some(plan)) = (paths.next(), paths.next()) else {
        return Err("give the path of a JTL and of its JMX".into());
    };
    let script = Script::new(&jmx::read(File::open(plan)?, &Limits::JMX)?, &[])?;
    let started = Instant::now();
    let dependencies = Dependencies::new(&script);
    let mut matcher = Matcher::new(&script);
    let mut checker = Checker::new(&script, &dependencies);
    let mut rows = 0;
    let mut iterations = 0;
    jtl::read(File::open(results)?, &Settings::default(), |row| {
        checker.row(rows, row);
        matcher.row(rows, row, &mut |row, answer| {
            checker.answer(row, answer, &mut |placed| {
                iterations = iterations.max(placed.iteration);
            });
        });
        rows += 1;
    })?;
    let totals = matcher.finish(&mut |row, answer| {
        checker.answer(row, answer, &mut |placed| {
            iterations = iterations.max(placed.iteration);
        });
    });
    let checked = checker.finish(&totals.hidden);
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{seconds:.3} s for {rows} rows, {} dependencies and up to {iterations} iterations",
        checked.checks.len()
    );
    Ok(())
}

//! Reads one JTL and prints how long it took, for the benchmarks. It prints counts only.

use std::error::Error;
use std::fs::File;
use std::time::Instant;

use redthread_ingest::jtl::{self, Settings};

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args_os().nth(1).ok_or("give the path of a JTL")?;
    let file = File::open(path)?;
    let bytes = file.metadata()?.len();
    let started = Instant::now();
    let summary = jtl::read(file, &Settings::default(), |row| {
        std::hint::black_box(row);
    })?;
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{seconds:.3} s for {} rows and {bytes} bytes",
        summary.rows + summary.nested
    );
    Ok(())
}

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use redthread_testgen::{Error, Scenario, generate};

/// Writes script.jmx, results.jtl, metrics.csv and expected.json for a synthetic run.
#[derive(Parser)]
struct Arguments {
    scenario: Scenario,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Folder for the files.
    #[arg(long)]
    out: PathBuf,
}

fn run(arguments: &Arguments) -> Result<(), Error> {
    generate(arguments.scenario, arguments.seed)?.write_to(&arguments.out)
}

fn main() -> ExitCode {
    match run(&Arguments::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

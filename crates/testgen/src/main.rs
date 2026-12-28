use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use redthread_testgen::{Error, Scenario, generate, write_big};

/// Writes script.jmx, results.jtl, metrics.csv, expected.json and slas.yaml for a synthetic run.
#[derive(Parser)]
struct Arguments {
    #[arg(required_unless_present = "jtl_bytes")]
    scenario: Option<Scenario>,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Folder for the files.
    #[arg(long)]
    out: PathBuf,
    /// Write only results.jtl, at least this large, from the login cascade over and over.
    #[arg(long)]
    jtl_bytes: Option<u64>,
}

fn run(arguments: &Arguments) -> Result<(), Error> {
    if let Some(bytes) = arguments.jtl_bytes {
        return big(arguments.seed, bytes, &arguments.out);
    }
    // Clap requires the scenario whenever the size is absent.
    let Some(scenario) = arguments.scenario else {
        return Ok(());
    };
    generate(scenario, arguments.seed)?.write_to(&arguments.out)
}

fn big(seed: u64, bytes: u64, folder: &Path) -> Result<(), Error> {
    let at = |path: &Path| {
        let path = path.to_owned();
        move |source: io::Error| Error::Write { path, source }
    };
    std::fs::create_dir_all(folder).map_err(at(folder))?;
    let path = folder.join("results.jtl");
    let mut file = File::create(&path).map_err(at(&path))?;
    write_big(seed, bytes, &mut file)?;
    file.flush().map_err(at(&path))
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let other = |scenario| scenario != Scenario::LoginCascade;
    if arguments.jtl_bytes.is_some() && arguments.scenario.is_some_and(other) {
        eprintln!("--jtl-bytes only writes the login cascade");
        return ExitCode::FAILURE;
    }
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

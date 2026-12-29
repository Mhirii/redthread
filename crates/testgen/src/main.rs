use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use redthread_testgen::{Error, Scenario, Trouble, generate, troubled, write_big};

/// Writes script.jmx, results.jtl, metrics.csv, expected.json and slas.yaml for a synthetic run.
#[derive(Parser)]
struct Arguments {
    #[arg(required_unless_present_any = ["jtl_bytes", "trouble"])]
    scenario: Option<Scenario>,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Folder for the files.
    #[arg(long)]
    out: PathBuf,
    /// Write only script.jmx and results.jtl, of a run with something to notice.
    #[arg(long, conflicts_with_all = ["scenario", "jtl_bytes"])]
    trouble: Option<Trouble>,
    /// Write only results.jtl, at least this large, from the login cascade over and over.
    #[arg(long)]
    jtl_bytes: Option<u64>,
}

fn run(arguments: &Arguments) -> Result<(), Error> {
    if let Some(bytes) = arguments.jtl_bytes {
        return big(arguments.seed, bytes, &arguments.out);
    }
    if let Some(trouble) = arguments.trouble {
        let (script, results) = troubled(trouble, arguments.seed)?;
        let folder = &arguments.out;
        std::fs::create_dir_all(folder).map_err(at(folder))?;
        for (name, content) in [("script.jmx", script), ("results.jtl", results)] {
            let path = folder.join(name);
            std::fs::write(&path, content).map_err(at(&path))?;
        }
        return Ok(());
    }
    // Clap requires the scenario whenever the size is absent.
    let Some(scenario) = arguments.scenario else {
        return Ok(());
    };
    generate(scenario, arguments.seed)?.write_to(&arguments.out)
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> Error {
    let path = path.to_owned();
    move |source| Error::Write { path, source }
}

fn big(seed: u64, bytes: u64, folder: &Path) -> Result<(), Error> {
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

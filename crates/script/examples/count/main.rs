//! Reads every JTL and JMX in a folder and prints how much of them was understood. A tool for
//! working on the parser, never part of the product.
//!
//! `cargo run --release -p redthread-script --example count -- <folder>`
//!
//! The files can be a client's, so it prints counts and fixed words only: no name, label,
//! address, path or any other text from them.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

mod report;

fn main() -> ExitCode {
    // A panic can quote the text it was working on.
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map(|at| (at.file(), at.line()));
        let _ = writeln!(io::stderr(), "stopped by a bug at {place:?}");
    }));
    let Some(folder) = std::env::args_os().nth(1) else {
        let _ = writeln!(io::stderr(), "give the folder to read");
        return ExitCode::FAILURE;
    };
    match report::write(Path::new(&folder), &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "stopped: {}", error.kind());
            ExitCode::FAILURE
        }
    }
}

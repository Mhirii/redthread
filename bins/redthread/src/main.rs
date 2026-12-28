//! One binary: a server, a worker or both, and the commands that manage people or analyze files.

mod analyze;
mod config;
mod manage;
mod run;
mod telemetry;

use std::process::ExitCode;

use clap::Parser;

use config::{Cli, Command};

#[tokio::main]
async fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Server(config) => run::server(config).await,
        Command::Worker(config) => run::worker(config).await,
        Command::All(config) => run::all(config).await,
        Command::Workspace(command) => manage::workspace(command).await,
        Command::User(command) => manage::user(command).await,
        Command::Analyze(config) => analyze::analyze(config).await.map_err(Into::into),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("redthread: {error}");
            ExitCode::FAILURE
        }
    }
}

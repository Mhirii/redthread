//! Everything the operator can set. The environment variables are the main way.

use std::net::IpAddr;

use clap::{Args, Parser, Subcommand};
use redthread_core::Role;

#[derive(Parser)]
#[command(version, about = "A detective board for performance test results.")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Answer HTTP requests.
    Server(ServerConfig),
    /// Run background jobs.
    Worker(WorkerConfig),
    /// Do both, for small installs.
    All(AllConfig),
    /// Manage workspaces.
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
    /// Manage people. Passwords are read from standard input.
    #[command(subcommand)]
    User(UserCommand),
}

#[derive(Args)]
pub struct Database {
    /// Postgres, such as postgres://user:password@host/redthread
    #[arg(long = "database-url", env = "DATABASE_URL", hide_env_values = true)]
    pub url: String,
}

/// What every long-running mode needs.
#[derive(Args)]
pub struct Common {
    #[command(flatten)]
    pub database: Database,
    /// The address to listen on.
    #[arg(long, env = "API_HOST", default_value = "127.0.0.1")]
    pub host: IpAddr,
    #[arg(long, env = "API_PORT", default_value_t = 8080)]
    pub port: u16,
    /// Where to send logs, metrics and traces over OTLP. Nothing is sent when unset.
    #[arg(long, env = "OTEL_EXPORTER_OTLP_ENDPOINT", hide_env_values = true)]
    pub otlp_endpoint: Option<String>,
}

#[derive(Args)]
pub struct Web {
    /// Where people reach Redthread, such as https://redthread.example.com
    #[arg(long, env = "PUBLIC_URL")]
    pub public_url: String,
    /// Signs the access tokens. At least 32 random characters, the same on every server.
    #[arg(long, env = "JWT_KEY", hide_env_values = true)]
    pub jwt_key: String,
    /// Accept a public address on plain HTTP. Passwords then travel unprotected.
    #[arg(long, env = "ALLOW_HTTP", value_parser = clap::value_parser!(bool), num_args = 1, default_value = "false")]
    pub allow_http: bool,
    /// The addresses of your own proxies, separated by commas.
    #[arg(long, env = "TRUSTED_PROXIES", value_delimiter = ',')]
    pub trusted_proxies: Vec<IpAddr>,
}

#[derive(Args)]
pub struct Work {
    /// How long ended sessions are kept.
    #[arg(long, env = "SESSION_RETENTION_DAYS", default_value_t = 90)]
    pub session_retention_days: u16,
    /// How long a worker can stay silent before another one takes its jobs.
    #[arg(long, env = "WORKER_RECOVERY_SECONDS", default_value_t = 300,
          value_parser = clap::value_parser!(u32).range(5..))]
    pub worker_recovery_seconds: u32,
}

#[derive(Args)]
pub struct ServerConfig {
    #[command(flatten)]
    pub common: Common,
    #[command(flatten)]
    pub web: Web,
}

#[derive(Args)]
pub struct WorkerConfig {
    #[command(flatten)]
    pub common: Common,
    #[command(flatten)]
    pub work: Work,
}

#[derive(Args)]
pub struct AllConfig {
    #[command(flatten)]
    pub common: Common,
    #[command(flatten)]
    pub web: Web,
    #[command(flatten)]
    pub work: Work,
}

#[derive(Subcommand)]
pub enum WorkspaceCommand {
    /// Create a workspace.
    Create {
        name: String,
        #[command(flatten)]
        database: Database,
    },
}

#[derive(Subcommand)]
pub enum UserCommand {
    /// Add someone. They can log in, but see nothing until they have a role.
    Add {
        email: String,
        #[command(flatten)]
        database: Database,
    },
    /// Give someone a role in a workspace: view, edit or admin.
    SetRole {
        email: String,
        workspace: String,
        role: Role,
        #[command(flatten)]
        database: Database,
    },
    /// Set a new password and log the person out everywhere.
    ResetPassword {
        email: String,
        #[command(flatten)]
        database: Database,
    },
}

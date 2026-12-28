//! Everything the operator can set. The environment variables are the main way.

use std::net::IpAddr;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use redthread_core::{MAX_PARTS, PART_SIZE, Role};

pub const GB: u64 = 1 << 30;
/// S3 limits how many parts a file has.
#[expect(clippy::cast_possible_wrap, reason = "it is 78")]
const MAX_UPLOAD_GB: i64 = (MAX_PARTS * PART_SIZE / GB) as i64;

#[derive(Parser)]
#[command(
    version,
    about = "A detective board for performance test results.",
    after_help = "Some settings are only read from the environment:\n  \
                  DATABASE_URL  Postgres, such as postgres://user:password@host/redthread\n  \
                  JWT_KEY       Signs the access tokens, for server and all. At least 32 random \
                  characters, the same on every server.\n  \
                  S3_ACCESS_KEY_ID and S3_SECRET_ACCESS_KEY  For the file storage"
)]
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

/// A setting that is secret, so it has no flag: other users of the machine can see those.
pub fn secret(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("the environment variable {name} isn't set"))
}

/// What every long-running mode needs.
#[derive(Args)]
pub struct Common {
    /// The address to listen on.
    #[arg(long, env = "API_HOST", default_value = "127.0.0.1")]
    pub host: IpAddr,
    #[arg(long, env = "API_PORT", default_value_t = 8080)]
    pub port: u16,
    /// Where to send logs, metrics and traces over OTLP. Nothing is sent when unset.
    #[arg(long, env = "OTEL_EXPORTER_OTLP_ENDPOINT", hide_env_values = true)]
    pub otlp_endpoint: Option<String>,
    #[command(flatten)]
    pub storage: Storage,
}

/// Where uploaded files are kept. Any S3-compatible storage works.
#[derive(Args)]
pub struct Storage {
    /// The address of the storage, such as https://s3.example.com. Amazon's own when unset.
    #[arg(long, env = "S3_ENDPOINT", hide_env_values = true)]
    pub s3_endpoint: Option<String>,
    #[arg(long, env = "S3_REGION", default_value = "us-east-1")]
    pub s3_region: String,
    /// It must exist already.
    #[arg(long, env = "S3_BUCKET")]
    pub s3_bucket: String,
    /// Put the bucket in the path of each address. Turn it off for a storage that wants it in the
    /// host name.
    #[arg(long, env = "S3_PATH_STYLE", value_parser = clap::value_parser!(bool), num_args = 1, default_value = "true")]
    pub s3_path_style: bool,
}

#[derive(Args)]
pub struct Web {
    /// Where people reach Redthread, such as https://redthread.example.com
    #[arg(long, env = "PUBLIC_URL")]
    pub public_url: String,
    /// Accept a public address on plain HTTP. Passwords then travel unprotected.
    #[arg(long, env = "ALLOW_HTTP", value_parser = clap::value_parser!(bool), num_args = 1, default_value = "false")]
    pub allow_http: bool,
    /// The addresses of your own proxies, separated by commas.
    #[arg(long, env = "TRUSTED_PROXIES", value_delimiter = ',')]
    pub trusted_proxies: Vec<IpAddr>,
    /// A JSON file with your own wording for lines of the pages, such as {"login.title": "Welcome"}
    #[arg(long, env = "TEXT_FILE")]
    pub text_file: Option<PathBuf>,
    /// The biggest JTL file, in GB.
    #[arg(long, env = "UPLOAD_LIMIT_GB", default_value_t = 5,
          value_parser = clap::value_parser!(u8).range(1..=MAX_UPLOAD_GB))]
    pub upload_limit_gb: u8,
}

#[derive(Args)]
pub struct Work {
    /// How long ended sessions are kept.
    #[arg(long, env = "SESSION_RETENTION_DAYS", default_value_t = 90)]
    pub session_retention_days: u16,
    /// How long an unfinished upload waits for its next part before it is deleted.
    #[arg(long, env = "UPLOAD_RETENTION_DAYS", default_value_t = 7,
          value_parser = clap::value_parser!(u16).range(1..))]
    pub upload_retention_days: u16,
    /// Holds each file while it is read, up to 4 at once. The system's own folder when unset.
    #[arg(long, env = "TEMP_FOLDER")]
    pub temp_folder: Option<PathBuf>,
    /// The biggest JTL once it is unpacked, in GB.
    #[arg(long, env = "UNPACKED_LIMIT_GB", default_value_t = 20,
          value_parser = clap::value_parser!(u32).range(1..))]
    pub unpacked_limit_gb: u32,
    /// The biggest script once it is unpacked, in MB.
    #[arg(long, env = "SCRIPT_LIMIT_MB", default_value_t = 50,
          value_parser = clap::value_parser!(u32).range(1..))]
    pub script_limit_mb: u32,
    /// How deep the XML of a file can be nested.
    #[arg(long, env = "NESTING_LIMIT", default_value_t = 100,
          value_parser = clap::value_parser!(u16).range(1..))]
    pub nesting_limit: u16,
    /// The longest single value in a file, in MB.
    #[arg(long, env = "VALUE_LIMIT_MB", default_value_t = 10,
          value_parser = clap::value_parser!(u16).range(1..))]
    pub value_limit_mb: u16,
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
    Create { name: String },
}

#[derive(Subcommand)]
pub enum UserCommand {
    /// Add someone. They can log in, but see nothing until they have a role.
    Add { email: String },
    /// Give someone a role in a workspace, or in one project of it: view, edit or admin.
    SetRole {
        email: String,
        workspace: String,
        role: Role,
        /// Only for this project. Without a role on the workspace, they see nothing else in it.
        #[arg(long)]
        project: Option<String>,
    },
    /// Set a new password and log the person out everywhere.
    ResetPassword { email: String },
}

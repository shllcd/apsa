use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod call;
mod check;
mod compat;
mod db;
mod error;
mod gen_ts;
#[cfg(feature = "lsp")]
mod lsp;
mod schema;

use error::Result;

#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Run the language server")]
    Lsp,
    #[command(about = "Check Apsa schemas and report diagnostics")]
    Check {
        #[arg(help = "Schema files or directories to check")]
        paths: Vec<PathBuf>,
        #[arg(long, help = "Write one JSON object per diagnostic to stdout")]
        jsonl: bool,
    },
    #[command(about = "Compare a schema against a previous schema or IR snapshot")]
    Compat {
        #[arg(help = "Previous .apsa file, schema directory or .ir.json snapshot")]
        previous: PathBuf,
        #[arg(required = true, num_args = 1.., help = "Current schema files or directories")]
        current: Vec<PathBuf>,
        #[arg(long, help = "Database host module when several schemas declare tables")]
        db_host: Option<String>,
    },
    #[command(name = "gen-ts", about = "Generate TypeScript modules for service-reachable types")]
    GenTs {
        #[arg(help = "Schema files or directories")]
        paths: Vec<PathBuf>,
        #[arg(long, help = "Directory to write TypeScript modules to")]
        out: PathBuf,
        #[arg(long, help = "Database host module when several schemas declare tables")]
        db_host: Option<String>,
    },
    #[command(about = "Send one unary request and write the raw response body to stdout")]
    Call {
        #[arg(help = "Endpoint: tcp://HOST:PORT, uds://PATH or http://HOST:PORT")]
        endpoint: String,
        #[arg(help = "Fully qualified service name")]
        service: String,
        #[arg(help = "Method name")]
        method: String,
        #[arg(long, help = "File with the encoded request body")]
        input: Option<PathBuf>,
        #[arg(long, default_value_t = 30_000, help = "Request timeout in milliseconds")]
        timeout_ms: u64,
        #[arg(long = "header", help = "Request header as name=value")]
        headers: Vec<String>,
    },
    #[command(about = "Manage database migrations")]
    Db {
        #[command(subcommand)]
        command: DbCommand,
    },
}

#[derive(Subcommand)]
enum DbCommand {
    #[command(about = "Generate a migration from the schema diff and register it")]
    Make {
        #[arg(help = "Migration name, lowercase with underscores")]
        name: String,
        #[arg(help = "Schema files or directories")]
        paths: Vec<PathBuf>,
        #[arg(long, default_value = "migrations", help = "Directory that holds migrations")]
        migrations: PathBuf,
        #[arg(long, help = "Database host module when several schemas declare tables")]
        db_host: Option<String>,
    },
    #[command(about = "Verify a snapshot and replace the store with it")]
    Restore {
        #[arg(help = "Snapshot file")]
        snapshot: PathBuf,
        #[arg(help = "Store file to replace")]
        store: PathBuf,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("apsa: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<bool> {
    match cli.command {
        Command::Lsp => Ok(run_lsp()),
        Command::Check { paths, jsonl } => check::run(&paths, jsonl),
        Command::Compat { previous, current, db_host } => compat::run(&previous, &current, db_host.as_deref()),
        Command::GenTs { paths, out, db_host } => gen_ts::run(&paths, &out, db_host.as_deref()),
        Command::Call { endpoint, service, method, input, timeout_ms, headers } => {
            futures_lite::future::block_on(call::run(call::Call { endpoint, service, method, input, timeout_ms, headers }))
        }
        Command::Db { command } => match command {
            DbCommand::Make { name, paths, migrations, db_host } => db::make(&name, &paths, &migrations, db_host.as_deref()),
            DbCommand::Restore { snapshot, store } => db::restore(&snapshot, &store),
        },
    }
}

#[cfg(feature = "lsp")]
fn run_lsp() -> bool {
    lsp::run()
}

#[cfg(not(feature = "lsp"))]
fn run_lsp() -> bool {
    eprintln!("apsa was built without the `lsp` feature; rebuild with `--features lsp`");
    false
}

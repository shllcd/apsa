use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[cfg(feature = "lsp")]
mod lsp;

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
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Lsp => run_lsp(),
    }
}

#[cfg(feature = "lsp")]
fn run_lsp() -> ExitCode {
    lsp::run()
}

#[cfg(not(feature = "lsp"))]
fn run_lsp() -> ExitCode {
    eprintln!("apsa was built without the `lsp` feature; rebuild with `--features lsp`");
    ExitCode::FAILURE
}

use std::path::PathBuf;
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
    #[command(about = "Check Apsa schemas and report diagnostics")]
    Check {
        #[arg(help = "Schema files to check")]
        paths: Vec<PathBuf>,
        #[arg(long, help = "Write one JSON object per diagnostic to stdout")]
        jsonl: bool,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Lsp => run_lsp(),
        Command::Check { paths, jsonl } => check(&paths, jsonl),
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

fn check(paths: &[PathBuf], jsonl: bool) -> ExitCode {
    let mut is_failed = false;
    for path in paths {
        let source = match std::fs::read_to_string(path) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("apsa check: {path:?}: {error}");
                is_failed = true;
                continue;
            }
        };
        for diagnostic in apsa_idl::diagnose(&source, &path.display().to_string()) {
            is_failed |= diagnostic.severity == apsa_idl::Severity::Error;
            report(&diagnostic, jsonl);
        }
    }
    if is_failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

#[expect(clippy::print_stdout, reason = "a check report belongs on stdout")]
fn report(diagnostic: &apsa_idl::Diagnostic, jsonl: bool) {
    if jsonl {
        match serde_json::to_string(diagnostic) {
            Ok(line) => println!("{line}"),
            Err(error) => eprintln!("apsa check: {error}"),
        }
    } else {
        println!("[{}] {}", diagnostic.code.name(), diagnostic.rendered);
    }
}

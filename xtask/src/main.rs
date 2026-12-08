use std::ffi::OsString;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let passed = match std::env::args().nth(1).as_deref() {
        Some("ci") => ci(),
        _ => {
            eprintln!("usage: cargo xtask <ci|check-deps>");
            false
        }
    };
    if passed { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn ci() -> bool {
    run(&["fmt", "--all", "--check"])
        && run(&["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"])
        && run(&["test", "--workspace", "--locked"])
}

fn cargo(args: &[&str]) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")));
    command.args(args);
    command
}

fn run(args: &[&str]) -> bool {
    eprintln!("==> cargo {}", args.join(" "));
    match cargo(args).status() {
        Ok(status) => status.success(),
        Err(error) => {
            eprintln!("{error}");
            false
        }
    }
}

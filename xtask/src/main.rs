use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const SKILL_PATH: &str = "skills/apsa-idl-diagnostics/SKILL.md";

fn main() -> ExitCode {
    let passed = match std::env::args().nth(1).as_deref() {
        Some("ci") => ci(),
        Some("skill") => skill(false),
        Some("skill-check") => skill(true),
        _ => {
            eprintln!("usage: cargo xtask <ci|skill|skill-check>");
            false
        }
    };
    if passed { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn skill(is_check: bool) -> bool {
    let path = root().join(SKILL_PATH);
    let content = apsa_idl::render_skill();
    if is_check {
        return match std::fs::read_to_string(&path) {
            Ok(existing) if existing == content => true,
            Ok(_) => {
                eprintln!("{SKILL_PATH} is stale; run `cargo xtask skill`");
                false
            }
            Err(error) => {
                eprintln!("{SKILL_PATH}: {error}");
                false
            }
        };
    }
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!("{}: {error}", parent.display());
        return false;
    }
    match std::fs::write(&path, content) {
        Ok(()) => {
            eprintln!("wrote {SKILL_PATH}");
            true
        }
        Err(error) => {
            eprintln!("{}: {error}", path.display());
            false
        }
    }
}

fn ci() -> bool {
    run(&["fmt", "--all", "--check"])
        && skill(true)
        && run(&["clippy", "--workspace", "--all-targets", "--all-features", "--locked", "--", "-D", "warnings"])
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

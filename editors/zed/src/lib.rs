use zed_extension_api::{self as zed, LanguageServerId, LanguageServerInstallationStatus, Result, Worktree, process::Command};

const BINARY: &str = "apsa";
const CRATE_MANIFEST: &str = "crates/apsa_cli/Cargo.toml";

struct ApsaExtension {
    command: Option<String>,
}

impl ApsaExtension {
    fn cargo_home() -> Option<String> {
        std::env::var("CARGO_HOME")
            .ok()
            .filter(|home| !home.is_empty())
            .or_else(|| std::env::var("HOME").ok().map(|home| format!("{home}/.cargo")))
    }

    fn home_binary(home: &str) -> String {
        format!("{home}/bin/{BINARY}")
    }

    fn is_file(path: &str) -> bool {
        std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
    }

    fn installed(worktree: &Worktree) -> Option<String> {
        if let Some(command) = worktree.which(BINARY) {
            return Some(command);
        }
        if let Some(home) = std::env::var("CARGO_HOME").ok().filter(|home| !home.is_empty()) {
            let command = Self::home_binary(&home);
            if Self::is_file(&command) {
                return Some(command);
            }
        }
        let command = Self::home_binary(&format!("{}/.cargo", std::env::var("HOME").ok()?));
        Self::is_file(&command).then_some(command)
    }

    fn install(worktree: &Worktree, language_server_id: &LanguageServerId) -> Result<String> {
        let cargo =
            worktree.which("cargo").ok_or("`cargo` is not on PATH, so the `apsa` binary cannot be built; install Rust and retry")?;
        let root = worktree.root_path();
        if worktree.read_text_file(CRATE_MANIFEST).is_err() {
            return Err(format!(
                "`{BINARY}` is not installed and {root} is not an apsa checkout; run `cargo install --path crates/apsa_cli --features lsp --locked` in an apsa checkout"
            ));
        }
        let home = Self::cargo_home().ok_or("neither `CARGO_HOME` nor `HOME` is set, so the install location is unknown")?;

        zed::set_language_server_installation_status(language_server_id, &LanguageServerInstallationStatus::Downloading);
        let output = Command::new(cargo)
            .args(["install", "--path", &format!("{root}/{CRATE_MANIFEST}"), "--features", "lsp", "--locked", "--root", &home])
            .output()
            .map_err(|error| format!("failed to run `cargo install`: {error}"))?;
        if output.status != Some(0) {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            zed::set_language_server_installation_status(language_server_id, &LanguageServerInstallationStatus::Failed(stderr.clone()));
            return Err(format!("`cargo install` failed: {stderr}"));
        }
        zed::set_language_server_installation_status(language_server_id, &LanguageServerInstallationStatus::None);
        Ok(Self::home_binary(&home))
    }
}

impl zed::Extension for ApsaExtension {
    fn new() -> Self {
        Self { command: None }
    }

    fn language_server_command(&mut self, language_server_id: &LanguageServerId, worktree: &Worktree) -> Result<zed::Command> {
        let command = match self.command.clone() {
            Some(command) => command,
            None => {
                let command = match Self::installed(worktree) {
                    Some(command) => command,
                    None => Self::install(worktree, language_server_id)?,
                };
                self.command = Some(command.clone());
                command
            }
        };
        Ok(zed::Command { command, args: vec!["lsp".to_owned()], env: Vec::new() })
    }
}

zed::register_extension!(ApsaExtension);

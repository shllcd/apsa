use zed_extension_api::{self as zed, LanguageServerId, Result, Worktree};

struct ApsaExtension;

impl zed::Extension for ApsaExtension {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<zed::Command> {
        let command = worktree.which("apsa").ok_or_else(|| {
            "apsa not found in PATH; run `cargo install --path crates/apsa_cli --features lsp`"
                .to_owned()
        })?;
        Ok(zed::Command {
            command,
            args: vec!["lsp".to_owned()],
            env: Vec::new(),
        })
    }
}

zed::register_extension!(ApsaExtension);

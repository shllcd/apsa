use std::process::ExitCode;

pub fn run() -> ExitCode {
    match apsa_lsp::server::serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("apsa lsp: {error}");
            ExitCode::FAILURE
        }
    }
}

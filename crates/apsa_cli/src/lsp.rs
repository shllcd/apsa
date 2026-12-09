pub fn run() -> bool {
    match apsa_lsp::server::serve() {
        Ok(()) => true,
        Err(error) => {
            eprintln!("apsa lsp: {error}");
            false
        }
    }
}

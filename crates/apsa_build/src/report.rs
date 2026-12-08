use serde::Serialize;

use crate::compat::CompatReport;
use crate::output::FileKind;

#[derive(Clone, Debug, Serialize)]
pub struct GeneratedSummary {
    pub path: String,
    pub kind: FileKind,
    pub hash: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BuildReport {
    pub generated: Vec<GeneratedSummary>,
    pub watched: Vec<String>,
    pub warnings: Vec<String>,
    pub db_host: Option<String>,
    pub manifest: String,
    pub compat: Option<CompatReport>,
}

impl BuildReport {
    #[expect(clippy::print_stdout, reason = "build scripts emit Cargo directives on stdout")]
    pub fn emit_cargo_directives(&self) {
        let mut emitted = std::collections::BTreeSet::new();
        for path in self.watched.iter().chain(std::iter::once(&self.manifest)) {
            if emitted.insert(path.as_str()) {
                println!("cargo:rerun-if-changed={path}");
            }
        }
        for variable in ["OUT_DIR", "CARGO_MANIFEST_DIR"] {
            println!("cargo:rerun-if-env-changed={variable}");
        }
    }
}

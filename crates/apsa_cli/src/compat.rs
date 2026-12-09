use std::path::{Path, PathBuf};

use apsa_build::{Compiler, Snapshot};

use crate::error::Result;
use crate::schema;

pub fn run(previous: &Path, current: &[PathBuf], db_host: Option<&str>) -> Result<bool> {
    let previous = load(previous, db_host)?;
    let compiler = schema::compiler(current, &schema::scratch_dir(), db_host)?;
    let report = compiler.check_compat_with(&previous)?;
    emit(&report);
    Ok(!report.is_breaking)
}

fn load(path: &Path, db_host: Option<&str>) -> Result<Snapshot> {
    if path.extension().is_some_and(|extension| extension == "json") {
        return Ok(Compiler::read_snapshot(path)?);
    }
    let compiler = schema::compiler(&[path.to_path_buf()], &schema::scratch_dir(), db_host)?;
    Ok(compiler.schema_snapshot()?)
}

#[expect(clippy::print_stdout, reason = "a compatibility report belongs on stdout")]
fn emit(report: &apsa_build::CompatReport) {
    let rendered = report.render();
    if !rendered.is_empty() {
        println!("{rendered}");
    }
}

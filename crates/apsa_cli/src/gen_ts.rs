use std::path::{Path, PathBuf};

use apsa_build::Compiler;

use crate::error::Result;
use crate::schema;

pub fn run(paths: &[PathBuf], out: &Path, db_host: Option<&str>) -> Result<bool> {
    let mut config = schema::config(paths, &out.join(".apsa"), db_host).with_ts_dir(out);
    config.emit_rust = false;
    config.emit_database = false;
    let report = Compiler::new(config)?.generate()?;
    emit(&report);
    Ok(true)
}

#[expect(clippy::print_stdout, reason = "generated paths belong on stdout")]
fn emit(report: &apsa_build::BuildReport) {
    for file in &report.generated {
        println!("{}", file.path);
    }
}

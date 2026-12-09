use std::path::{Path, PathBuf};

use apsa_build::{Compiler, Config};

use crate::error::Result;

pub fn config(paths: &[PathBuf], out_dir: &Path, db_host: Option<&str>) -> Config {
    let paths = if paths.is_empty() { vec![PathBuf::from("schema")] } else { paths.to_vec() };
    let mut config = Config::new(out_dir);
    for path in paths {
        if path.is_dir() {
            config = config.with_schema_root(path);
        } else {
            let root = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
            config = config.with_schema_root(root);
        }
    }
    match db_host {
        Some(name) => config.with_db_host(name),
        None => config,
    }
}

pub fn compiler(paths: &[PathBuf], out_dir: &Path, db_host: Option<&str>) -> Result<Compiler> {
    Ok(Compiler::new(config(paths, out_dir, db_host))?)
}

pub fn scratch_dir() -> PathBuf {
    std::env::temp_dir().join("apsa-cli")
}

#![expect(clippy::expect_used, reason = "test harness")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use apsa_build::{Compiler, Config};

pub const CRATE_PATH_SHIM: &str = "crate::apsa";

pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn generate(crate_path: &str) -> BTreeMap<String, String> {
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("generated-{}", crate_path.replace(':', "_")));
    let _ = std::fs::remove_dir_all(&target);
    let config = Config::new(&target).with_schema_root(fixtures()).with_crate_path(crate_path);
    let compiler = Compiler::new(config).expect("compiler");
    let report = compiler.generate().expect("generate");
    let mut files = BTreeMap::new();
    for generated in report.generated {
        let path = PathBuf::from(&generated.path);
        let name = path.file_name().and_then(|name| name.to_str()).expect("file name").to_owned();
        let contents = std::fs::read_to_string(&path).expect("generated file");
        files.insert(name, contents);
    }
    files
}

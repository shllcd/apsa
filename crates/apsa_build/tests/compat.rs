#![expect(clippy::expect_used, reason = "test harness")]

use std::path::{Path, PathBuf};

use apsa_build::{Compiler, Config, Snapshot, SnapshotModule};

fn case(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("compat-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("case dir");
    root
}

fn write(dir: &Path, name: &str, contents: &str) {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent");
    }
    std::fs::write(path, contents).expect("write");
}

fn snapshot(path: &str, source: &str) -> Snapshot {
    Snapshot {
        version: Snapshot::VERSION,
        modules: vec![SnapshotModule { path: path.to_owned(), schema: apsa_idl::parse(source).expect("schema") }],
    }
}

#[test]
fn breaking_changes_are_reported() {
    let dir = case("breaking");
    write(&dir, "app.apsa", "namespace app;\nstruct User { 1: id: uuid; }\n");
    let compiler = Compiler::new(Config::new(dir.join("out")).with_schema_root(&dir)).expect("compiler");
    let report = compiler
        .check_compat_with(&snapshot("app.apsa", "namespace app;\nstruct User { 1: id: uuid; 2: email: string; }\n"))
        .expect("compat");
    assert!(report.is_breaking);
    assert!(report.render().contains("field 2 (`email`) removed"));
}

#[test]
fn safe_additions_are_reported_without_breaking() {
    let dir = case("safe");
    write(&dir, "app.apsa", "namespace app;\nstruct User { 1: id: uuid; 2: email: string?; }\n");
    let compiler = Compiler::new(Config::new(dir.join("out")).with_schema_root(&dir)).expect("compiler");
    let report = compiler.check_compat_with(&snapshot("app.apsa", "namespace app;\nstruct User { 1: id: uuid; }\n")).expect("compat");
    assert!(!report.is_breaking);
    assert!(report.render().contains("field 2 (`email`) added"));
}

#[test]
fn added_and_removed_modules_are_reported() {
    let dir = case("modules");
    write(&dir, "app.apsa", "namespace app;\nstruct User { 1: id: uuid; }\n");
    let previous = Snapshot {
        version: Snapshot::VERSION,
        modules: vec![
            SnapshotModule {
                path: "app.apsa".to_owned(),
                schema: apsa_idl::parse("namespace app;\nstruct User { 1: id: uuid; }\n").expect("schema"),
            },
            SnapshotModule {
                path: "gone.apsa".to_owned(),
                schema: apsa_idl::parse("namespace gone;\nstruct Gone { 1: id: uuid; }\n").expect("schema"),
            },
        ],
    };
    let compiler = Compiler::new(Config::new(dir.join("out")).with_schema_root(&dir)).expect("compiler");
    let report = compiler.check_compat_with(&previous).expect("compat");
    assert!(report.is_breaking);
    let rendered = report.render();
    assert!(rendered.contains("gone.apsa: breaking: module: removed"), "{rendered}");
}

#[test]
fn strict_generation_refuses_breaking_changes() {
    let dir = case("strict");
    write(&dir, "app.apsa", "namespace app;\nstruct User { 1: id: uuid; }\n");
    let previous = snapshot("app.apsa", "namespace app;\nstruct User { 1: id: uuid; 2: email: string?; }\n");
    let path = dir.join("snapshot.json");
    std::fs::write(&path, previous.to_json().expect("json")).expect("write snapshot");
    let mut config = Config::new(dir.join("out")).with_schema_root(&dir);
    config.compat_snapshot = Some(path);
    config.is_compat_strict = true;
    let compiler = Compiler::new(config).expect("compiler");
    let error = compiler.generate().expect_err("breaking change");
    assert!(error.to_string().contains("compatibility failure"), "{error}");
}

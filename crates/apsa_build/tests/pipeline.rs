#![expect(clippy::expect_used, clippy::panic, reason = "test harness")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use apsa_build::{BuildError, Compiler, Config};

fn case(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pipeline-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("case dir");
    root
}

fn write(dir: &Path, name: &str, contents: &str) {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent");
    }
    std::fs::write(path, contents).expect("write schema");
}

fn compiler(schema: &Path, out: &Path) -> Compiler {
    Compiler::new(Config::new(out).with_schema_root(schema)).expect("config")
}

fn error_of(result: Result<apsa_build::BuildReport, BuildError>) -> BuildError {
    match result {
        Ok(_) => panic!("expected an error"),
        Err(error) => error,
    }
}

fn message(error: &BuildError) -> String {
    error.to_string()
}

#[test]
fn duplicate_module_names_are_rejected() {
    let root = case("duplicate-stems");
    write(&root, "one/dup.apsa", "namespace one;\nstruct A { 1: id: uuid; }\n");
    write(&root, "two/dup.apsa", "namespace two;\nstruct B { 1: id: uuid; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(message(&error).contains("module `dup` is produced by both"), "{error}");
}

#[test]
fn missing_imports_are_rejected() {
    let root = case("missing-import");
    write(&root, "a.apsa", "namespace a;\nimport \"nope.apsa\";\nstruct A { 1: id: uuid; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(message(&error).contains("unresolved import"), "{error}");
}

#[test]
fn unused_imports_are_rejected() {
    let root = case("unused-import");
    write(&root, "common.apsa", "namespace common;\nstruct Page { 1: id: uuid; }\n");
    write(&root, "a.apsa", "namespace a;\nimport \"common.apsa\";\nstruct A { 1: id: uuid; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(message(&error).contains("is never used"), "{error}");
}

#[test]
fn unresolved_types_are_rejected() {
    let root = case("unresolved-type");
    write(&root, "a.apsa", "namespace a;\nstruct A { 1: id: Missing; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(error.is_schema(), "{error}");
}

#[test]
fn files_outside_the_schema_root_are_rejected() {
    let root = case("escape");
    let outside = case("escape-outside");
    write(&outside, "a.apsa", "namespace a;\nstruct A { 1: id: uuid; }\n");
    let config = Config::new(root.join("out")).with_schema_root(&root).with_schema_file(outside.join("a.apsa"));
    let compiler = Compiler::new(config).expect("config");
    let error = error_of(compiler.check());
    assert!(message(&error).contains("outside every configured schema root"), "{error}");
}

#[test]
fn every_broken_file_is_reported() {
    let root = case("multiple-broken");
    write(&root, "a.apsa", "namespace a;\nstruct A { 1: id: Missing; }\n");
    write(&root, "b.apsa", "namespace b;\nstruct B { 1: id: uuid\n}\n");
    match error_of(compiler(&root, &root.join("out")).check()) {
        BuildError::InvalidSchema { errors } => assert!(errors.len() >= 2, "expected both files, got {errors:?}"),
        other => panic!("unexpected error: {other}"),
    }
}

#[test]
fn tables_in_services_are_rejected() {
    let root = case("table-in-service");
    write(
        &root,
        "a.apsa",
        "namespace a;\ntable Row pk=id { 1: id: uuid; }\nstruct Request { 1: id: uuid; }\nservice S { rpc Get @1 (Request) -> Row; }\n",
    );
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(error.is_schema(), "{error}");
}

#[test]
fn services_that_reach_a_table_through_a_struct_are_rejected() {
    let root = case("reach-table");
    write(
        &root,
        "a.apsa",
        "namespace a;\ntable Row pk=id { 1: id: uuid; }\nstruct Wrapper { 1: rows: [Row]; }\nstruct Request { 1: id: uuid; }\nservice S { rpc Get @1 (Request) -> Wrapper; }\n",
    );
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(error.is_schema(), "{error}");
}

#[test]
fn unions_in_tables_are_rejected() {
    let root = case("union-in-table");
    write(&root, "a.apsa", "namespace a;\nunion U { 1: A { 1: id: uuid; } }\ntable T pk=id { 1: id: uuid; 2: value: U; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(error.is_schema(), "{error}");
}

#[test]
fn two_database_modules_require_an_explicit_host() {
    let root = case("two-hosts");
    write(&root, "a.apsa", "namespace a;\ntable A pk=id { 1: id: uuid; }\n");
    write(&root, "b.apsa", "namespace b;\ntable B pk=id { 1: id: uuid; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(message(&error).contains("set db_host explicitly"), "{error}");
    let config = Config::new(root.join("out")).with_schema_root(&root).with_db_host("b");
    let compiler = Compiler::new(config).expect("config");
    let report = compiler.check().expect("explicit host");
    assert_eq!(report.db_host.as_deref(), Some("b"));
}

#[test]
fn repeated_runs_produce_identical_bytes() {
    let root = case("determinism");
    write(&root, "common.apsa", "namespace common;\nstruct Page<T> { 1: items: [T]; }\n");
    write(&root, "a.apsa", "namespace a;\nimport \"common.apsa\";\nstruct A { 1: page: common.Page<u32>; }\n");
    let out = root.join("out");
    let first = compiler(&root, &out).generate().expect("first run");
    let mut contents = BTreeMap::new();
    for generated in &first.generated {
        contents.insert(generated.path.clone(), std::fs::read_to_string(&generated.path).expect("generated"));
    }
    let second = compiler(&root, &out).generate().expect("second run");
    for generated in &second.generated {
        let again = std::fs::read_to_string(&generated.path).expect("generated");
        assert_eq!(contents.get(&generated.path), Some(&again));
    }
    assert_eq!(
        first.generated.iter().map(|file| &file.path).collect::<Vec<_>>(),
        second.generated.iter().map(|file| &file.path).collect::<Vec<_>>()
    );
}

#[test]
fn stale_files_listed_in_the_manifest_are_removed() {
    let root = case("stale");
    write(&root, "a.apsa", "namespace a;\nstruct A { 1: id: uuid; }\n");
    write(&root, "b.apsa", "namespace b;\nstruct B { 1: id: uuid; }\n");
    let out = root.join("out");
    compiler(&root, &out).generate().expect("first run");
    assert!(out.join("b.rs").exists());
    std::fs::remove_file(root.join("b.apsa")).expect("remove schema");
    compiler(&root, &out).generate().expect("second run");
    assert!(!out.join("b.rs").exists());
    assert!(out.join("a.rs").exists());
}

#[test]
fn manifests_record_inputs_and_config() {
    let root = case("manifest");
    write(&root, "a.apsa", "namespace a;\nstruct A { 1: id: uuid; }\n");
    let out = root.join("out");
    compiler(&root, &out).generate().expect("generate");
    let text = std::fs::read_to_string(out.join("manifest.json")).expect("manifest");
    let manifest: apsa_build::OutputManifest = serde_json::from_str(&text).expect("parse manifest");
    assert_eq!(manifest.version, apsa_build::OutputManifest::VERSION);
    assert_eq!(manifest.inputs.len(), 1);
    assert!(manifest.files.iter().any(|file| file.path == "a.rs"));
}

#[test]
fn unordered_map_keys_are_rejected() {
    let root = case("map-keys");
    write(&root, "a.apsa", "namespace a;\nstruct A { 1: values: {f64: string}; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(message(&error).contains("map key"), "{error}");
}

#[test]
fn database_emission_can_be_disabled() {
    let root = case("without-database");
    write(&root, "a.apsa", "namespace a;\ntable users pk=id { 1: id: uuid; }\n");
    let out = root.join("out");
    let config = Config::new(&out).with_schema_root(&root);
    let mut config = config;
    config.emit_database = false;
    let report = Compiler::new(config).expect("config").generate().expect("generate");
    let contents = std::fs::read_to_string(&report.generated[0].path).expect("module");
    assert!(!contents.contains("pub mod db"));
}

#[test]
fn generic_structures_in_tables_are_rejected() {
    let root = case("generic-table");
    write(&root, "a.apsa", "namespace a;\nstruct Page<T> { 1: items: [T]; }\ntable rows pk=id { 1: id: uuid; 2: page: Page<uuid>; }\n");
    let error = error_of(compiler(&root, &root.join("out")).check());
    assert!(message(&error).contains("generic"), "{error}");
}

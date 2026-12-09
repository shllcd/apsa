#![expect(clippy::expect_used, reason = "test harness")]

use std::path::{Path, PathBuf};

use apsa_build::{Compiler, Config, MigrationPlan, Snapshot, SnapshotModule, Step};

fn case(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("migrations-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("case dir");
    root
}

fn write(dir: &Path, contents: &str) {
    std::fs::write(dir.join("app.apsa"), contents).expect("write schema");
}

fn compiler(dir: &Path, version: u64) -> Compiler {
    let mut config = Config::new(dir.join("out")).with_schema_root(dir);
    config.next_migration_version = version;
    Compiler::new(config).expect("compiler")
}

fn snapshot(source: &str) -> Snapshot {
    Snapshot {
        version: Snapshot::VERSION,
        modules: vec![SnapshotModule { path: "app.apsa".to_owned(), schema: apsa_idl::parse(source).expect("schema") }],
    }
}

fn build_plan(dir: &Path, previous: &Snapshot, version: u64) -> MigrationPlan {
    compiler(dir, version).plan_migration(previous, "change").expect("plan").0
}

const V1: &str = "namespace app;\ntable users pk=id { 1: id: uuid; 2: email: string; }\n";

#[test]
fn unchanged_schema_produces_no_migration() {
    let dir = case("unchanged");
    write(&dir, V1);
    let plan = build_plan(&dir, &snapshot(V1), 2);
    assert!(plan.is_empty(), "{plan:?}");
}

#[test]
fn added_required_field_requires_a_row_transform() {
    let dir = case("required");
    let next = "namespace app;\ntable users pk=id { 1: id: uuid; 2: email: string; 3: age: u32; }\n";
    write(&dir, next);
    let plan = build_plan(&dir, &snapshot(V1), 2);
    assert!(plan.steps.contains(&Step::AddField { table: "users".to_owned(), field: "age".to_owned(), id: 3 }), "{plan:?}");
    assert!(plan.steps.contains(&Step::TransformRows { table: "users".to_owned() }), "{plan:?}");
    let skeleton = plan.render("add_age").expect("render");
    assert!(skeleton.contents.contains("tx.transform_rows(\"users\""));
    assert!(!skeleton.contents.contains("fn down"));
    assert!(skeleton.contents.contains("fn version(&self) -> u64 {\n        2\n    }"));
}

#[test]
fn added_optional_field_rewrites_rows() {
    let dir = case("optional");
    let next = "namespace app;\ntable users pk=id { 1: id: uuid; 2: email: string; 3: age: u32?; }\n";
    write(&dir, next);
    let plan = build_plan(&dir, &snapshot(V1), 2);
    assert!(plan.steps.contains(&Step::TransformRows { table: "users".to_owned() }), "{plan:?}");
}

#[test]
fn indexes_and_buckets_render_ddl_calls() {
    let dir = case("ddl");
    let next = "namespace app;\ntable users pk=id { 1: id: uuid; 2: email: string; index by_email (email) unique; bucket avatar key=id max=1MiB; }\n";
    write(&dir, next);
    let plan = build_plan(&dir, &snapshot(V1), 3);
    let skeleton = plan.render("indexes_and_buckets").expect("render");
    assert!(skeleton.contents.contains("tx.rebuild_index(\"users\", \"by_email\")?;"), "{}", skeleton.contents);
    assert!(skeleton.contents.contains("tx.create_bucket(\"users\", \"avatar\")?;"), "{}", skeleton.contents);
}

#[test]
fn dropped_tables_and_fields_are_planned() {
    let dir = case("drops");
    write(&dir, "namespace app;\ntable teams pk=id { 1: id: uuid; }\n");
    let plan = build_plan(&dir, &snapshot(V1), 2);
    assert!(plan.steps.contains(&Step::DropTable { table: "users".to_owned() }), "{plan:?}");
    assert!(plan.steps.contains(&Step::CreateTable { table: "teams".to_owned() }), "{plan:?}");

    write(&dir, "namespace app;\ntable users pk=id { 1: id: uuid; }\n");
    let plan = build_plan(&dir, &snapshot(V1), 2);
    assert!(plan.steps.contains(&Step::DropField { table: "users".to_owned(), field: "email".to_owned(), id: 2 }), "{plan:?}");
}

#[test]
fn queue_changes_are_planned() {
    let dir = case("queues");
    let old = "namespace app;\nqueue Jobs { job Welcome @1 { 1: id: uuid; }; }\n";
    let new = "namespace app;\nqueue Jobs { job Welcome @1 { 1: id: uuid; }; job Cleanup @2 { 1: id: uuid; }; }\n";
    write(&dir, new);
    let plan = build_plan(&dir, &snapshot(old), 2);
    assert!(plan.steps.contains(&Step::AddJob { queue: "Jobs".to_owned(), job: "Cleanup".to_owned() }), "{plan:?}");
    assert!(!plan.render("cleanup").expect("render").contents.contains("tx.create_queue"));
}

#[test]
fn added_and_dropped_queues_render_ddl_calls() {
    let dir = case("queue-ddl");
    let old = "namespace app;\nqueue Jobs { job Welcome @1 { 1: id: uuid; }; }\n";
    let new = "namespace app;\nqueue Mail { job Welcome @1 { 1: id: uuid; }; }\n";
    write(&dir, new);
    let plan = build_plan(&dir, &snapshot(old), 2);
    assert!(plan.steps.contains(&Step::DropQueue { queue: "Jobs".to_owned() }), "{plan:?}");
    assert!(plan.steps.contains(&Step::AddQueue { queue: "Mail".to_owned() }), "{plan:?}");
    let skeleton = plan.render("move_queue").expect("render");
    assert!(skeleton.contents.contains("tx.create_queue(\"Mail\")?;"), "{}", skeleton.contents);
    assert!(skeleton.contents.contains("tx.drop_queue(\"Jobs\")?;"), "{}", skeleton.contents);
}

#[test]
fn snapshots_round_trip_through_json() {
    let snapshot = snapshot(V1);
    let text = snapshot.to_json().expect("json");
    let parsed = Snapshot::parse(&text).expect("parse");
    assert_eq!(parsed.to_json().expect("json"), text);
}

#[test]
fn a_normal_build_does_not_advance_the_snapshot() {
    let dir = case("no-advance");
    write(&dir, V1);
    let path = dir.join("migrations/.ir.json");
    std::fs::create_dir_all(dir.join("migrations")).expect("migrations dir");
    let config = Config::new(dir.join("out")).with_schema_root(&dir).with_snapshot(&path);
    let compiler = Compiler::new(config).expect("compiler");
    compiler.generate().expect("generate");
    assert!(!path.exists());
    compiler.write_ir_snapshot().expect("write snapshot");
    assert!(path.exists());
}

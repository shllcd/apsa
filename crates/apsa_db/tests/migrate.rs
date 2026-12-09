mod support;

use std::path::Path;

use apsa_codec::{Decode, Encode};
use apsa_db::{
    FieldDescriptor, FieldKind, IndexDescriptor, IndexKeyDescriptor, Migration, MigrationTx, Migrator, OpenOptions, Result,
    SchemaDescriptor, Store, Table, TableDescriptor, all, find_one, get, insert,
};
use futures_lite::future::block_on;
use support::TempDir;
use uuid::Uuid;

const USERS_V1: TableDescriptor = TableDescriptor {
    name: "users",
    primary_key: 1,
    fields: &[
        FieldDescriptor { id: 1, name: "id", kind: FieldKind::Uuid, is_optional: false, default: None },
        FieldDescriptor { id: 2, name: "email", kind: FieldKind::Str, is_optional: false, default: None },
    ],
    indexes: &[IndexDescriptor { name: "by_email", keys: &[IndexKeyDescriptor { field: 2, is_multi: false }], is_unique: true }],
    buckets: &[],
    references: &[],
};

const USERS_V2: TableDescriptor = TableDescriptor {
    name: "users",
    primary_key: 1,
    fields: &[
        FieldDescriptor { id: 1, name: "id", kind: FieldKind::Uuid, is_optional: false, default: None },
        FieldDescriptor { id: 2, name: "email", kind: FieldKind::Str, is_optional: false, default: None },
        FieldDescriptor { id: 3, name: "created", kind: FieldKind::Time, is_optional: false, default: Some(&[0]) },
    ],
    indexes: &[IndexDescriptor { name: "by_email", keys: &[IndexKeyDescriptor { field: 2, is_multi: false }], is_unique: true }],
    buckets: &[],
    references: &[],
};

const USERS_REQUIRED: TableDescriptor = TableDescriptor {
    name: "users",
    primary_key: 1,
    fields: &[
        FieldDescriptor { id: 1, name: "id", kind: FieldKind::Uuid, is_optional: false, default: None },
        FieldDescriptor { id: 2, name: "email", kind: FieldKind::Str, is_optional: false, default: None },
        FieldDescriptor { id: 3, name: "nickname", kind: FieldKind::Str, is_optional: false, default: None },
    ],
    indexes: &[],
    buckets: &[],
    references: &[],
};

const SCHEMA_V1: SchemaDescriptor =
    SchemaDescriptor { name: "blog", format_version: apsa_db::STORE_FORMAT_VERSION, latest_migration: 1, tables: &[USERS_V1], queues: &[] };

const SCHEMA_V2: SchemaDescriptor =
    SchemaDescriptor { name: "blog", format_version: apsa_db::STORE_FORMAT_VERSION, latest_migration: 2, tables: &[USERS_V2], queues: &[] };

const SCHEMA_REQUIRED: SchemaDescriptor = SchemaDescriptor {
    name: "blog",
    format_version: apsa_db::STORE_FORMAT_VERSION,
    latest_migration: 2,
    tables: &[USERS_REQUIRED],
    queues: &[],
};

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
struct UserV1 {
    id: Uuid,
    email: String,
}

impl Table for UserV1 {
    type NewRow = UserV1;
    type Patch = ();
    type Key = Uuid;

    const DESCRIPTOR: TableDescriptor = USERS_V1;

    fn key(&self) -> Self::Key {
        self.id
    }

    fn from_new(row: Self::NewRow) -> Self {
        row
    }

    fn apply_patch(&mut self, _patch: Self::Patch) -> Result<()> {
        Ok(())
    }

    fn index_entries(&self) -> apsa_db::Result<Vec<apsa_db::IndexEntry>> {
        Ok(Vec::new())
    }

    fn reference_entries(&self) -> apsa_db::Result<Vec<apsa_db::ReferenceEntry>> {
        Ok(Vec::new())
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
struct UserV2 {
    id: Uuid,
    email: String,
    created: u64,
}

impl Table for UserV2 {
    type NewRow = UserV2;
    type Patch = ();
    type Key = Uuid;

    const DESCRIPTOR: TableDescriptor = USERS_V2;

    fn key(&self) -> Self::Key {
        self.id
    }

    fn from_new(row: Self::NewRow) -> Self {
        row
    }

    fn apply_patch(&mut self, _patch: Self::Patch) -> Result<()> {
        Ok(())
    }

    fn index_entries(&self) -> apsa_db::Result<Vec<apsa_db::IndexEntry>> {
        Ok(Vec::new())
    }

    fn reference_entries(&self) -> apsa_db::Result<Vec<apsa_db::ReferenceEntry>> {
        Ok(Vec::new())
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
struct UserV3 {
    id: Uuid,
    email: String,
    nickname: String,
}

impl Table for UserV3 {
    type NewRow = UserV3;
    type Patch = ();
    type Key = Uuid;

    const DESCRIPTOR: TableDescriptor = USERS_REQUIRED;

    fn key(&self) -> Self::Key {
        self.id
    }

    fn from_new(row: Self::NewRow) -> Self {
        row
    }

    fn apply_patch(&mut self, _patch: Self::Patch) -> Result<()> {
        Ok(())
    }

    fn index_entries(&self) -> apsa_db::Result<Vec<apsa_db::IndexEntry>> {
        Ok(Vec::new())
    }

    fn reference_entries(&self) -> apsa_db::Result<Vec<apsa_db::ReferenceEntry>> {
        Ok(Vec::new())
    }
}

struct CreateUsers;

impl Migration for CreateUsers {
    fn version(&self) -> u64 {
        1
    }

    fn name(&self) -> &'static str {
        "create_users"
    }

    fn up(&self, tx: &mut MigrationTx<'_>) -> Result<()> {
        tx.create_table("users")
    }
}

struct AddDefaulted;

impl Migration for AddDefaulted {
    fn version(&self) -> u64 {
        2
    }

    fn name(&self) -> &'static str {
        "add_defaulted"
    }

    fn up(&self, _tx: &mut MigrationTx<'_>) -> Result<()> {
        Ok(())
    }
}

struct AddRequired;

impl Migration for AddRequired {
    fn version(&self) -> u64 {
        2
    }

    fn name(&self) -> &'static str {
        "add_required"
    }

    fn up(&self, _tx: &mut MigrationTx<'_>) -> Result<()> {
        Ok(())
    }
}

struct FillRequired;

impl Migration for FillRequired {
    fn version(&self) -> u64 {
        2
    }

    fn name(&self) -> &'static str {
        "fill_required"
    }

    fn up(&self, tx: &mut MigrationTx<'_>) -> Result<()> {
        tx.transform_rows("users", |row| {
            row.set_field(3, "nick")?;
            Ok(())
        })?;
        Ok(())
    }
}

#[expect(clippy::expect_used, reason = "test helper")]
fn open_v1(path: &Path) -> Store {
    Store::open_writer(path, &SCHEMA_V1, OpenOptions::default()).expect("open v1")
}

#[expect(clippy::expect_used, reason = "test helper")]
fn seed_v1(path: &Path) -> Uuid {
    let store = open_v1(path);
    block_on(Migrator::new(vec![Box::new(CreateUsers)]).up(&store)).expect("v1");
    let id = Uuid::from_u128(5);
    block_on(store.write(move |tx| insert::<UserV1>(tx, &USERS_V1, UserV1 { id, email: "a@example.com".to_owned() }))).expect("seed");
    store.close().expect("close");
    id
}

#[test]
fn defaulted_field_is_filled_and_index_rebuilt() {
    let directory = TempDir::new("migrate-default");
    let path = directory.store();
    let id = seed_v1(&path);
    let store = Store::open_writer(&path, &SCHEMA_V2, OpenOptions::default()).expect("open v2");
    assert!(store.is_gated());
    let applied = block_on(Migrator::new(vec![Box::new(CreateUsers), Box::new(AddDefaulted)]).up(&store)).expect("v2");
    assert_eq!(applied, vec![2]);
    assert!(!store.is_gated());
    let row = store.read(|tx| get::<UserV2>(tx, &USERS_V2, &id)).expect("get").expect("row");
    assert_eq!(row.created, 0);
    assert_eq!(row.email, "a@example.com");
    let found = store.read(|tx| find_one::<UserV2>(tx, &USERS_V2, &USERS_V2.indexes[0], &("a@example.com".to_owned(),))).expect("find");
    assert!(found.is_some());
}

#[test]
fn required_field_without_value_fails_and_keeps_state() {
    let directory = TempDir::new("migrate-required");
    let path = directory.store();
    let id = seed_v1(&path);
    let store = Store::open_writer(&path, &SCHEMA_REQUIRED, OpenOptions::default()).expect("open required");
    let error = block_on(Migrator::new(vec![Box::new(CreateUsers), Box::new(AddRequired)]).up(&store)).expect_err("must fail");
    assert!(matches!(error, apsa_db::Error::Migration { .. }));
    assert!(store.is_gated());
    let status = Migrator::new(vec![Box::new(CreateUsers), Box::new(AddRequired)]).status(&store).expect("status");
    assert_eq!(status.applied_version, 1);
    drop(store);

    let store = Store::open_writer(&path, &SCHEMA_REQUIRED, OpenOptions::default()).expect("reopen");
    let applied = block_on(Migrator::new(vec![Box::new(CreateUsers), Box::new(FillRequired)]).up(&store)).expect("fill");
    assert_eq!(applied, vec![2]);
    let row = store.read(|tx| get::<UserV3>(tx, &USERS_REQUIRED, &id)).expect("get").expect("row");
    assert_eq!(row.nickname, "nick");
}

#[test]
fn newer_binary_and_fingerprint_drift_are_rejected() {
    let directory = TempDir::new("migrate-gate");
    let path = directory.store();
    seed_v1(&path);
    let store = Store::open_writer(&path, &SCHEMA_V2, OpenOptions::default()).expect("open v2");
    block_on(Migrator::new(vec![Box::new(CreateUsers), Box::new(AddDefaulted)]).up(&store)).expect("v2");
    store.close().expect("close");

    let older = Store::open_writer(&path, &SCHEMA_V1, OpenOptions::default());
    assert!(matches!(older, Err(apsa_db::Error::SchemaDrift { .. })));

    const DRIFT: SchemaDescriptor = SchemaDescriptor {
        name: "blog",
        format_version: apsa_db::STORE_FORMAT_VERSION,
        latest_migration: 2,
        tables: &[USERS_V1],
        queues: &[],
    };
    let drift = Store::open_writer(&path, &DRIFT, OpenOptions::default());
    assert!(matches!(drift, Err(apsa_db::Error::SchemaDrift { .. })));
}

#[test]
fn snapshot_is_written_before_migrating() {
    let directory = TempDir::new("migrate-snapshot");
    let path = directory.store();
    seed_v1(&path);
    let store = Store::open_writer(&path, &SCHEMA_V2, OpenOptions::default()).expect("open v2");
    let applied = block_on(Migrator::new(vec![Box::new(CreateUsers), Box::new(AddDefaulted)]).up_with_snapshot(&store, directory.path()))
        .expect("snapshot migration");
    assert_eq!(applied, vec![2]);
    let snapshots: Vec<_> = std::fs::read_dir(directory.path())
        .expect("dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".snapshot"))
        .collect();
    assert_eq!(snapshots.len(), 1);
    assert!(snapshots[0].contains("00000001"));
}

#[test]
fn status_and_noop_migration_are_idempotent() {
    let directory = TempDir::new("migrate-status");
    let path = directory.store();
    seed_v1(&path);
    let store = Store::open_writer(&path, &SCHEMA_V2, OpenOptions::default()).expect("open v2");
    let migrator = Migrator::new(vec![Box::new(CreateUsers), Box::new(AddDefaulted)]);
    let status = migrator.status(&store).expect("status");
    assert_eq!(status.applied_version, 1);
    assert_eq!(status.latest_version, 2);
    assert_eq!(status.pending, vec![(2, "add_defaulted")]);
    block_on(migrator.up(&store)).expect("up");
    let second = block_on(migrator.up(&store)).expect("up again");
    assert!(second.is_empty());
    let rows = store.read(|tx| all::<UserV2>(tx, &USERS_V2)?.collect(10)).expect("all");
    assert_eq!(rows.len(), 1);
}

#[test]
fn invalid_migration_lists_are_reported() {
    let directory = TempDir::new("migrate-invalid");
    let path = directory.store();
    let store = open_v1(&path);
    let migrator = Migrator::new(vec![Box::new(AddDefaulted)]);
    assert!(matches!(migrator.status(&store), Err(apsa_db::Error::Migration { .. })));
}

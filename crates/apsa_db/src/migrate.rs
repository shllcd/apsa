use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::path::{Path, PathBuf};

use redb::{ReadTransaction, TableError};

use crate::descriptor::{QueueDescriptor, SchemaDescriptor, TableDescriptor};
use crate::error::{Error, Result, StorageError};
use crate::internal::{
    APPLIED_VERSION_KEY, COUNTERS_TABLE, DdlOp, FINGERPRINT_KEY, JOB_SEQUENCE_KEY, LAYOUT_PREFIX, META_TABLE, Overlay, Scan, base_get,
    base_scan, bytes_table, decode_u64, dedup_table, encode_u64, failed_table, history_key, jobs_table, layout_key, queue_counter,
    queue_registry_key,
};
use crate::layout::{Layout, SplitField, join_fields, split_fields};
use crate::store::raw::ReaderExt;
use crate::store::{Store, WriteFuture, WriteTx};
use crate::table::layout_entries;
use apsa_codec::{Decode, Encode};

pub trait Migration: Send + Sync {
    fn version(&self) -> u64;
    fn name(&self) -> &'static str;
    fn up(&self, tx: &mut MigrationTx<'_>) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationStatus {
    pub applied_version: u64,
    pub latest_version: u64,
    pub pending: Vec<(u64, &'static str)>,
}

pub struct Migrator {
    migrations: Vec<std::sync::Arc<dyn Migration>>,
}

impl Migrator {
    #[must_use]
    pub fn new(migrations: Vec<Box<dyn Migration>>) -> Self {
        let mut migrations: Vec<std::sync::Arc<dyn Migration>> = migrations.into_iter().map(std::sync::Arc::from).collect();
        migrations.sort_by_key(|migration| migration.version());
        Self { migrations }
    }

    fn validate(&self) -> Result<()> {
        let mut names = BTreeSet::new();
        for (expected, migration) in (1u64..).zip(self.migrations.iter()) {
            if migration.version() != expected {
                return Err(Error::Migration { reason: format!("expected migration {expected} but found {}", migration.version()) });
            }
            if !names.insert(migration.name()) {
                return Err(Error::Migration { reason: format!("duplicate migration name `{}`", migration.name()) });
            }
        }
        Ok(())
    }

    pub fn status(&self, store: &Store) -> Result<MigrationStatus> {
        self.validate()?;
        let read = store.begin_read()?;
        let applied = base_get(&read, META_TABLE, APPLIED_VERSION_KEY.as_bytes())?.and_then(|bytes| decode_u64(&bytes)).unwrap_or(0);
        let latest = self.migrations.last().map_or(0, |migration| migration.version());
        let pending = self
            .migrations
            .iter()
            .filter(|migration| migration.version() > applied)
            .map(|migration| (migration.version(), migration.name()))
            .collect();
        Ok(MigrationStatus { applied_version: applied, latest_version: latest, pending })
    }

    pub async fn up(&self, store: &Store) -> Result<Vec<u64>> {
        self.run(store, None).await
    }

    pub async fn up_with_snapshot(&self, store: &Store, snapshot_dir: &Path) -> Result<Vec<u64>> {
        self.run(store, Some(snapshot_dir)).await
    }

    async fn run(&self, store: &Store, snapshot_dir: Option<&Path>) -> Result<Vec<u64>> {
        self.validate()?;
        if store.is_reader() {
            return Err(Error::ReadOnly);
        }
        let status = self.status(store)?;
        let pending: Vec<&std::sync::Arc<dyn Migration>> =
            self.migrations.iter().filter(|migration| migration.version() > status.applied_version).collect();
        if pending.is_empty() {
            return Ok(Vec::new());
        }
        let _lock = MigrationLock::acquire(store.path()).await?;
        if let Some(directory) = snapshot_dir {
            let before = self.status(store)?.applied_version;
            crate::backup::snapshot(store.path(), directory, before)?;
        }
        let mut applied = Vec::new();
        for migration in pending {
            let version = migration.version();
            let completed = run_migration(store, std::sync::Arc::clone(migration)).await?;
            if completed {
                applied.push(version);
            }
        }
        let final_status = self.status(store)?;
        let ready = final_status.applied_version == store.schema().latest_migration;
        store.set_gate(final_status.applied_version, ready, if ready { None } else { Some("the store requires migrations".to_owned()) });
        Ok(applied)
    }
}

struct MigrationLock {
    file: std::fs::File,
}

impl MigrationLock {
    async fn acquire(store_path: &Path) -> Result<Self> {
        let path = lock_path(store_path);
        let file = std::fs::OpenOptions::new().create(true).read(true).write(true).truncate(false).open(&path)?;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { file }),
                Err(std::fs::TryLockError::WouldBlock) => {
                    async_io::Timer::after(std::time::Duration::from_millis(10)).await;
                }
                Err(std::fs::TryLockError::Error(error)) => return Err(StorageError::Io(std::sync::Arc::new(error)).into()),
            }
        }
    }
}

impl Drop for MigrationLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn lock_path(store_path: &Path) -> PathBuf {
    let mut name = store_path.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

async fn run_migration(store: &Store, migration: std::sync::Arc<dyn Migration>) -> Result<bool> {
    let version = migration.version();
    let name = migration.name();
    let schema = store.schema();
    let fingerprint = store.fingerprint();
    let future: WriteFuture<bool, Error> = store.write_unchecked(move |tx: &mut WriteTx<'_>| {
        let current = read_meta(tx, APPLIED_VERSION_KEY)?.and_then(|bytes| decode_u64(&bytes)).unwrap_or(0);
        if current >= version {
            return Ok(false);
        }
        let mut migration_tx = MigrationTx::new(tx.base(), tx.batch(), schema);
        migration.up(&mut migration_tx)?;
        migration_tx.finalize(version, name, fingerprint)?;
        tx.absorb(migration_tx.into_overlay());
        Ok(true)
    });
    future.await
}

fn read_meta(tx: &WriteTx<'_>, key: &str) -> Result<Option<Vec<u8>>> {
    tx.lookup_bytes(META_TABLE, key.as_bytes())
}

pub struct MigrationTx<'a> {
    base: &'a ReadTransaction,
    batch: &'a Overlay,
    own: Overlay,
    schema: &'static SchemaDescriptor,
    touched: BTreeSet<String>,
    transformed: BTreeSet<String>,
}

impl<'a> MigrationTx<'a> {
    pub(crate) fn new(base: &'a ReadTransaction, batch: &'a Overlay, schema: &'static SchemaDescriptor) -> Self {
        Self { base, batch, own: Overlay::default(), schema, touched: BTreeSet::new(), transformed: BTreeSet::new() }
    }

    pub(crate) fn into_overlay(self) -> Overlay {
        self.own
    }

    pub fn create_table(&mut self, table: &str) -> Result<()> {
        let descriptor = self.table(table)?;
        self.put(META_TABLE, layout_key(descriptor.name), Layout::from_table(descriptor).encode());
        self.add_counter(&crate::internal::row_counter(descriptor.name), 0);
        for bucket in descriptor.buckets {
            self.add_counter(&crate::internal::bucket_counter(descriptor.name, bucket.name), 0);
        }
        self.touched.insert(descriptor.name.to_owned());
        Ok(())
    }

    pub fn drop_table(&mut self, table: &str) -> Result<()> {
        let Some(descriptor) = self.schema.table(table) else {
            return Ok(());
        };
        self.drop_named(&crate::internal::rows_table(descriptor.name));
        for index in descriptor.indexes {
            self.drop_named(&crate::internal::index_table(descriptor.name, index.name));
        }
        for reference in descriptor.references {
            self.drop_named(&crate::internal::reference_table(descriptor.name, reference.field));
        }
        for bucket in descriptor.buckets {
            self.drop_named(&crate::internal::bucket_table(descriptor.name, bucket.name));
            self.remove_counter(&crate::internal::bucket_counter(descriptor.name, bucket.name));
        }
        self.remove_counter(&crate::internal::row_counter(descriptor.name));
        self.remove_meta(&layout_key(descriptor.name));
        Ok(())
    }

    pub fn create_bucket(&mut self, table: &str, bucket: &str) -> Result<()> {
        let descriptor = self.table(table)?;
        if descriptor.bucket(bucket).is_none() {
            return Err(Error::Migration { reason: format!("table `{}` has no bucket `{bucket}`", descriptor.name) });
        }
        self.add_counter(&crate::internal::bucket_counter(descriptor.name, bucket), 0);
        Ok(())
    }

    pub fn drop_bucket(&mut self, table: &str, bucket: &str) -> Result<()> {
        let descriptor = self.table(table)?;
        self.drop_named(&crate::internal::bucket_table(descriptor.name, bucket));
        self.remove_counter(&crate::internal::bucket_counter(descriptor.name, bucket));
        Ok(())
    }

    pub fn rebuild_index(&mut self, table: &str, index: &str) -> Result<()> {
        let descriptor = self.table(table)?;
        let Some(definition) = descriptor.index(index) else {
            return Err(Error::Migration { reason: format!("table `{table}` has no index `{index}`") });
        };
        let name = crate::internal::index_table(descriptor.name, definition.name);
        self.drop_named(&name);
        let rows = self.scan_all(&crate::internal::rows_table(descriptor.name))?;
        for (key, row) in rows {
            let (indexes, _references) = layout_entries(descriptor, &row, &key)?;
            for (position, prefix) in indexes {
                if descriptor.indexes.get(position).is_some_and(|candidate| candidate.name == definition.name) {
                    let mut entry = prefix;
                    entry.extend_from_slice(&key);
                    self.put(name.clone(), entry, Vec::new());
                }
            }
        }
        self.touched.insert(descriptor.name.to_owned());
        Ok(())
    }

    pub fn drop_index(&mut self, table: &str, index: &str) -> Result<()> {
        let descriptor = self.table(table)?;
        self.drop_named(&crate::internal::index_table(descriptor.name, index));
        self.touched.insert(descriptor.name.to_owned());
        Ok(())
    }

    pub fn create_queue(&mut self, queue: &str) -> Result<()> {
        let descriptor = self.queue(queue)?;
        self.put(META_TABLE, queue_registry_key(descriptor.name), Vec::new());
        for kind in ["pending", "running", "failed"] {
            self.add_counter(&queue_counter(descriptor.name, kind), 0);
        }
        Ok(())
    }

    pub fn drop_queue(&mut self, queue: &str) -> Result<()> {
        self.drop_named(&jobs_table(queue));
        self.drop_named(&dedup_table(queue));
        self.drop_named(&failed_table(queue));
        for kind in ["pending", "running", "failed"] {
            self.remove_counter(&queue_counter(queue, kind));
        }
        self.remove_meta(&queue_registry_key(queue));
        Ok(())
    }

    pub fn transform_rows<F>(&mut self, table: &str, mut run: F) -> Result<u64>
    where
        F: FnMut(&mut RawRow) -> Result<()>,
    {
        let descriptor = self.table(table)?;
        let old_layout = self.layout_for(descriptor.name)?.unwrap_or_else(|| Layout::from_table(descriptor));
        let new_layout = Layout::from_table(descriptor);
        let rows = self.scan_all(&crate::internal::rows_table(descriptor.name))?;
        let mut count = 0u64;
        for (key, row) in rows {
            let fields = split_fields(&old_layout, &row)?;
            let mut raw = RawRow::new(&old_layout, fields);
            run(&mut raw)?;
            let encoded = raw.encode(&new_layout)?;
            self.put(crate::internal::rows_table(descriptor.name), key, encoded);
            count += 1;
        }
        self.touched.insert(descriptor.name.to_owned());
        self.transformed.insert(descriptor.name.to_owned());
        Ok(count)
    }

    pub(crate) fn finalize(&mut self, version: u64, name: &'static str, fingerprint: u64) -> Result<()> {
        for table in self.schema.tables {
            self.rebuild_table(table)?;
            self.put(META_TABLE, layout_key(table.name), Layout::from_table(table).encode());
        }
        self.put(META_TABLE, APPLIED_VERSION_KEY.as_bytes().to_vec(), encode_u64(version));
        self.put(META_TABLE, FINGERPRINT_KEY.as_bytes().to_vec(), encode_u64(fingerprint));
        let applied_at_ms = now_ms();
        let mut history = Vec::new();
        history.extend_from_slice(&encode_u64(version));
        history.extend_from_slice(&encode_u64(applied_at_ms));
        history.extend_from_slice(&encode_u64(fingerprint));
        history.extend_from_slice(name.as_bytes());
        self.put(META_TABLE, history_key(version), history);
        if read_meta_from_overlay(&self.own, self.batch, JOB_SEQUENCE_KEY).is_none() {
            self.put(META_TABLE, JOB_SEQUENCE_KEY.as_bytes().to_vec(), encode_u64(0));
        }
        Ok(())
    }

    fn rebuild_table(&mut self, descriptor: &TableDescriptor) -> Result<()> {
        let old_layout = self.layout_for(descriptor.name)?.unwrap_or_else(|| Layout::from_table(descriptor));
        let new_layout = Layout::from_table(descriptor);
        if !self.touched.contains(descriptor.name) && old_layout == new_layout {
            return Ok(());
        }
        let rows = self.scan_all(&crate::internal::rows_table(descriptor.name))?;
        for index in descriptor.indexes {
            self.drop_named(&crate::internal::index_table(descriptor.name, index.name));
        }
        for reference in descriptor.references {
            self.drop_named(&crate::internal::reference_table(descriptor.name, reference.field));
        }
        for (key, row) in rows {
            let normalized = if old_layout == new_layout || self.transformed.contains(descriptor.name) {
                row
            } else {
                let fields = split_fields(&old_layout, &row)?;
                RawRow::new(&old_layout, fields).encode(&new_layout)?
            };
            let (indexes, references) = layout_entries(descriptor, &normalized, &key)?;
            for (position, prefix) in indexes {
                let Some(index) = descriptor.indexes.get(position) else {
                    continue;
                };
                let mut entry = prefix;
                entry.extend_from_slice(&key);
                self.put(crate::internal::index_table(descriptor.name, index.name), entry, Vec::new());
            }
            for (field, reference) in references {
                let mut entry = reference;
                entry.extend_from_slice(&key);
                self.put(crate::internal::reference_table(descriptor.name, field), entry, Vec::new());
            }
            self.put(crate::internal::rows_table(descriptor.name), key, normalized);
        }
        Ok(())
    }

    fn table(&self, name: &str) -> Result<&'static TableDescriptor> {
        self.schema.table(name).ok_or_else(|| Error::Migration { reason: format!("unknown table `{name}`") })
    }

    fn queue(&self, name: &str) -> Result<&'static QueueDescriptor> {
        self.schema.queue(name).ok_or_else(|| Error::Migration { reason: format!("unknown queue `{name}`") })
    }

    fn layout_for(&self, table: &str) -> Result<Option<Layout>> {
        let key = format!("{LAYOUT_PREFIX}{table}");
        match self.lookup_bytes(META_TABLE, key.as_bytes())? {
            Some(bytes) => Ok(Some(Layout::decode(&bytes)?)),
            None => Ok(None),
        }
    }

    fn put(&mut self, table: impl Into<String>, key: Vec<u8>, value: Vec<u8>) {
        self.own.put(&table.into(), key, value);
    }

    fn drop_named(&mut self, table: &str) {
        self.own.dropped.insert(table.to_owned());
        self.own.ddl.push(DdlOp::DropTable(table.to_owned()));
    }

    fn add_counter(&mut self, name: &str, delta: i64) {
        self.own.add_counter(name, delta);
    }

    fn remove_counter(&mut self, name: &str) {
        self.own.delete(COUNTERS_TABLE, name.as_bytes());
    }

    fn remove_meta(&mut self, key: &[u8]) {
        self.own.delete(META_TABLE, key);
    }

    fn lookup_bytes(&self, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if let Some(value) = self.own.get(table, key) {
            return Ok(value.cloned());
        }
        if let Some(value) = self.batch.get(table, key) {
            return Ok(value.cloned());
        }
        if self.own.dropped.contains(table) || self.batch.dropped.contains(table) {
            return Ok(None);
        }
        base_get(self.base, table, key)
    }

    fn scan_all(&self, table: &str) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut scan = self.scan_bytes(table, Bound::Unbounded, Bound::Unbounded, false)?;
        let mut rows = Vec::new();
        for item in scan.by_ref() {
            rows.push(item?);
        }
        Ok(rows)
    }

    fn scan_bytes(&self, table: &str, lower: Bound<Vec<u8>>, upper: Bound<Vec<u8>>, reverse: bool) -> Result<Scan<'_>> {
        let mut merged: BTreeMap<Vec<u8>, Option<Vec<u8>>> = BTreeMap::new();
        for (key, value) in self.batch.range(table, &lower, &upper, false) {
            merged.insert(key, value);
        }
        for (key, value) in self.own.range(table, &lower, &upper, false) {
            merged.insert(key, value);
        }
        let mut overlay: Vec<_> = merged.into_iter().collect();
        if reverse {
            overlay.reverse();
        }
        if self.own.dropped.contains(table) || self.batch.dropped.contains(table) {
            return Ok(Scan::new(Box::new(std::iter::empty()), overlay, reverse));
        }
        let base = match self.base.open_table(bytes_table(table)) {
            Ok(_) => base_scan(self.base, table, lower, upper, reverse)?,
            Err(TableError::TableDoesNotExist(_)) => Box::new(std::iter::empty()),
            Err(error) => return Err(StorageError::from(error).into()),
        };
        Ok(Scan::new(base, overlay, reverse))
    }
}

fn read_meta_from_overlay(own: &Overlay, batch: &Overlay, key: &str) -> Option<Vec<u8>> {
    own.get(META_TABLE, key.as_bytes())
        .and_then(|value| value.cloned())
        .or_else(|| batch.get(META_TABLE, key.as_bytes()).and_then(|value| value.cloned()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_millis() as u64).unwrap_or(0)
}

pub struct RawRow {
    original_layout: Layout,
    present: BTreeMap<u32, bool>,
    original: BTreeMap<u32, Vec<u8>>,
    changes: BTreeMap<u32, Option<Vec<u8>>>,
}

impl RawRow {
    fn new(layout: &Layout, fields: Vec<SplitField>) -> Self {
        let mut present = BTreeMap::new();
        let mut original = BTreeMap::new();
        for field in fields {
            present.insert(field.id, field.present);
            if field.present {
                original.insert(field.id, field.bytes);
            }
        }
        Self { original_layout: layout.clone(), present, original, changes: BTreeMap::new() }
    }

    pub fn get_field<T: for<'de> Decode<'de>>(&self, field: u32) -> Result<T> {
        let bytes = self.field_bytes(field)?;
        apsa_codec::from_slice(bytes).map_err(|error| Error::Migration { reason: format!("field {field} could not be decoded: {error}") })
    }

    pub fn set_field<T: Encode + ?Sized>(&mut self, field: u32, value: &T) -> Result<()> {
        let mut bytes = Vec::new();
        apsa_codec::encode_into(value, &mut bytes);
        self.changes.insert(field, Some(bytes));
        Ok(())
    }

    pub fn remove_field(&mut self, field: u32) -> Result<()> {
        if self.original_layout.field(field).is_none() {
            return Err(Error::Migration { reason: format!("unknown field {field}") });
        }
        self.changes.insert(field, None);
        Ok(())
    }

    #[must_use]
    pub fn is_present(&self, field: u32) -> bool {
        if let Some(change) = self.changes.get(&field) {
            return change.is_some();
        }
        self.present.get(&field).copied().unwrap_or(false)
    }

    fn field_bytes(&self, field: u32) -> Result<&[u8]> {
        if let Some(change) = self.changes.get(&field) {
            return change.as_deref().ok_or_else(|| Error::Migration { reason: format!("field {field} is absent") });
        }
        self.original.get(&field).map(Vec::as_slice).ok_or_else(|| Error::Migration { reason: format!("field {field} is absent") })
    }

    fn encode(&self, target: &Layout) -> Result<Vec<u8>> {
        let mut values: BTreeMap<u32, Option<Vec<u8>>> = BTreeMap::new();
        for field in &target.fields {
            if let Some(change) = self.changes.get(&field.id) {
                values.insert(field.id, change.clone());
                continue;
            }
            let original = self.original_layout.field(field.id);
            match original {
                Some(source) if source.kind == field.kind => {
                    if let Some(bytes) = self.original.get(&field.id) {
                        values.insert(field.id, Some(bytes.clone()));
                    } else {
                        values.insert(field.id, None);
                    }
                }
                _ => {
                    if original.is_some() {
                        return Err(Error::Migration { reason: format!("field {} changed kind and has no value", field.id) });
                    }
                    if field.is_optional || field.default.is_some() {
                        values.insert(field.id, None);
                    } else {
                        return Err(Error::Migration { reason: format!("field {} was added and has no value", field.id) });
                    }
                }
            }
        }
        join_fields(target, &values)
    }
}

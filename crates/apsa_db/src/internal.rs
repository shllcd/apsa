use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use redb::{ReadTransaction, ReadableTable, TableError};

use crate::descriptor::SchemaDescriptor;
use crate::error::{Error, Result, StorageError};

pub(crate) const META_TABLE: &str = "_meta";
pub(crate) const COUNTERS_TABLE: &str = "_counters";
pub(crate) const FORMAT_VERSION_KEY: &str = "format_version";
pub(crate) const APPLIED_VERSION_KEY: &str = "applied_version";
pub(crate) const FINGERPRINT_KEY: &str = "fingerprint";
pub(crate) const JOB_SEQUENCE_KEY: &str = "job_seq";
pub(crate) const LAYOUT_PREFIX: &str = "layout/";
pub(crate) const HISTORY_PREFIX: &str = "history/";
pub(crate) const QUEUE_REGISTRY_PREFIX: &str = "queue/";

pub(crate) type BytesTable<'a> = redb::TableDefinition<'a, &'static [u8], &'static [u8]>;

pub(crate) fn bytes_table(name: &str) -> BytesTable<'_> {
    redb::TableDefinition::new(name)
}

pub(crate) fn rows_table(table: &str) -> String {
    format!("rows/{table}")
}

pub(crate) fn index_table(table: &str, index: &str) -> String {
    format!("index/{table}/{index}")
}

pub(crate) fn reference_table(table: &str, field: u32) -> String {
    format!("ref/{table}/{field}")
}

pub(crate) fn bucket_table(table: &str, bucket: &str) -> String {
    format!("bucket/{table}/{bucket}")
}

pub(crate) fn jobs_table(queue: &str) -> String {
    format!("queue/{queue}/jobs")
}

pub(crate) fn dedup_table(queue: &str) -> String {
    format!("queue/{queue}/dedup")
}

pub(crate) fn failed_table(queue: &str) -> String {
    format!("queue/{queue}/failed")
}

pub(crate) fn row_counter(table: &str) -> String {
    format!("rows/{table}")
}

pub(crate) fn bucket_counter(table: &str, bucket: &str) -> String {
    format!("bucket/{table}/{bucket}")
}

pub(crate) fn queue_counter(queue: &str, kind: &str) -> String {
    format!("queue/{queue}/{kind}")
}

pub(crate) fn layout_key(table: &str) -> Vec<u8> {
    format!("{LAYOUT_PREFIX}{table}").into_bytes()
}

pub(crate) fn history_key(version: u64) -> Vec<u8> {
    format!("{HISTORY_PREFIX}{version:08}").into_bytes()
}

pub(crate) fn queue_registry_key(queue: &str) -> Vec<u8> {
    format!("{QUEUE_REGISTRY_PREFIX}{queue}").into_bytes()
}

pub(crate) fn encode_u64(value: u64) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

pub(crate) fn decode_u64(bytes: &[u8]) -> Option<u64> {
    bytes.try_into().ok().map(u64::from_be_bytes)
}

pub(crate) fn base_get(txn: &ReadTransaction, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
    match txn.open_table(bytes_table(table)) {
        Ok(handle) => {
            let value = handle.get(key).map_err(StorageError::from)?;
            Ok(value.map(|guard| guard.value().to_vec()))
        }
        Err(TableError::TableDoesNotExist(_)) => Ok(None),
        Err(error) => Err(StorageError::from(error).into()),
    }
}

pub(crate) type BaseIter = Box<dyn DoubleEndedIterator<Item = Result<(Vec<u8>, Vec<u8>)>> + 'static>;

pub(crate) fn base_scan(
    txn: &ReadTransaction,
    table: &str,
    lower: Bound<Vec<u8>>,
    upper: Bound<Vec<u8>>,
    reverse: bool,
) -> Result<BaseIter> {
    let handle = match txn.open_table(bytes_table(table)) {
        Ok(handle) => handle,
        Err(TableError::TableDoesNotExist(_)) => return Ok(Box::new(std::iter::empty())),
        Err(error) => return Err(StorageError::from(error).into()),
    };
    let lower_borrow = match &lower {
        Bound::Included(value) => Bound::Included(value.as_slice()),
        Bound::Excluded(value) => Bound::Excluded(value.as_slice()),
        Bound::Unbounded => Bound::Unbounded,
    };
    let upper_borrow = match &upper {
        Bound::Included(value) => Bound::Included(value.as_slice()),
        Bound::Excluded(value) => Bound::Excluded(value.as_slice()),
        Bound::Unbounded => Bound::Unbounded,
    };
    let range = handle.range_owned((lower_borrow, upper_borrow)).map_err(StorageError::from)?;
    let mapped = range.map(|item| {
        let (key, value) = item.map_err(StorageError::from)?;
        Ok((key.value().to_vec(), value.value().to_vec()))
    });
    if reverse { Ok(Box::new(mapped.rev())) } else { Ok(Box::new(mapped)) }
}

#[derive(Default, Clone)]
pub(crate) struct Overlay {
    pub(crate) tables: BTreeMap<String, BTreeMap<Vec<u8>, Option<Vec<u8>>>>,
    pub(crate) counters: BTreeMap<String, i64>,
    pub(crate) dropped: BTreeSet<String>,
    pub(crate) ddl: Vec<DdlOp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DdlOp {
    DropTable(String),
}

impl Overlay {
    pub(crate) fn put(&mut self, table: &str, key: Vec<u8>, value: Vec<u8>) {
        self.tables.entry(table.to_owned()).or_default().insert(key, Some(value));
    }

    pub(crate) fn delete(&mut self, table: &str, key: &[u8]) {
        if let Some(entries) = self.tables.get_mut(table) {
            entries.insert(key.to_vec(), None);
        } else {
            self.tables.entry(table.to_owned()).or_default().insert(key.to_vec(), None);
        }
    }

    pub(crate) fn get(&self, table: &str, key: &[u8]) -> Option<Option<&Vec<u8>>> {
        self.tables.get(table).and_then(|entries| entries.get(key)).map(|value| value.as_ref())
    }

    pub(crate) fn counter(&self, name: &str) -> i64 {
        self.counters.get(name).copied().unwrap_or(0)
    }

    pub(crate) fn add_counter(&mut self, name: &str, delta: i64) {
        *self.counters.entry(name.to_owned()).or_insert(0) += delta;
    }

    pub(crate) fn absorb(&mut self, other: Overlay) {
        for (table, entries) in other.tables {
            let target = self.tables.entry(table).or_default();
            for (key, value) in entries {
                target.insert(key, value);
            }
        }
        for (name, delta) in other.counters {
            *self.counters.entry(name).or_default() += delta;
        }
        self.dropped.extend(other.dropped);
        self.ddl.extend(other.ddl);
    }

    pub(crate) fn range(
        &self,
        table: &str,
        lower: &Bound<Vec<u8>>,
        upper: &Bound<Vec<u8>>,
        reverse: bool,
    ) -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
        let Some(entries) = self.tables.get(table) else {
            return Vec::new();
        };
        let mut selected: Vec<(Vec<u8>, Option<Vec<u8>>)> =
            entries.range((lower.clone(), upper.clone())).map(|(key, value)| (key.clone(), value.clone())).collect();
        if reverse {
            selected.reverse();
        }
        selected
    }
}

type OverlayItem = (Vec<u8>, Option<Vec<u8>>);
type BaseItem = (Vec<u8>, Vec<u8>);

pub struct Scan<'a> {
    base: BaseIter,
    overlay: std::vec::IntoIter<OverlayItem>,
    reverse: bool,
    base_peek: Option<Option<BaseItem>>,
    overlay_peek: Option<Option<OverlayItem>>,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> Scan<'a> {
    pub(crate) fn new(base: BaseIter, overlay: Vec<(Vec<u8>, Option<Vec<u8>>)>, reverse: bool) -> Self {
        Self { base, overlay: overlay.into_iter(), reverse, base_peek: None, overlay_peek: None, _marker: std::marker::PhantomData }
    }

    fn peek_base(&mut self) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        if self.base_peek.is_none() {
            self.base_peek = Some(self.base.next().transpose()?);
        }
        Ok(self.base_peek.as_ref().and_then(Option::as_ref).cloned())
    }

    fn take_base(&mut self) -> Option<(Vec<u8>, Vec<u8>)> {
        self.base_peek.take().flatten()
    }

    fn peek_overlay(&mut self) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        if self.overlay_peek.is_none() {
            self.overlay_peek = Some(self.overlay.next());
        }
        self.overlay_peek.as_ref().and_then(Option::as_ref).cloned()
    }

    fn take_overlay(&mut self) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        self.overlay_peek.take().flatten()
    }
}

impl Iterator for Scan<'_> {
    type Item = Result<(Vec<u8>, Vec<u8>)>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let base = match self.peek_base() {
                Ok(base) => base,
                Err(error) => return Some(Err(error)),
            };
            let overlay = self.peek_overlay();
            match (base, overlay) {
                (None, None) => return None,
                (Some(base), None) => {
                    self.take_base();
                    return Some(Ok(base));
                }
                (None, Some((key, value))) => {
                    self.take_overlay();
                    if let Some(value) = value {
                        return Some(Ok((key, value)));
                    }
                }
                (Some((base_key, base_value)), Some((overlay_key, overlay_value))) => {
                    let ordering = if self.reverse { overlay_key.cmp(&base_key) } else { base_key.cmp(&overlay_key) };
                    match ordering {
                        std::cmp::Ordering::Less => {
                            self.take_base();
                            return Some(Ok((base_key, base_value)));
                        }
                        std::cmp::Ordering::Greater => {
                            self.take_overlay();
                            if let Some(value) = overlay_value {
                                return Some(Ok((overlay_key, value)));
                            }
                        }
                        std::cmp::Ordering::Equal => {
                            self.take_base();
                            self.take_overlay();
                            if let Some(value) = overlay_value {
                                return Some(Ok((overlay_key, value)));
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn read_meta_u64(txn: &ReadTransaction, key: &str) -> Result<Option<u64>> {
    Ok(base_get(txn, META_TABLE, key.as_bytes())?.and_then(|bytes| decode_u64(&bytes)))
}

pub(crate) fn read_meta_bytes(txn: &ReadTransaction, key: &str) -> Result<Option<Vec<u8>>> {
    base_get(txn, META_TABLE, key.as_bytes())
}

pub(crate) fn fingerprint(schema: &SchemaDescriptor) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xFF;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    feed(schema.name.as_bytes());
    for table in schema.tables {
        feed(table.name.as_bytes());
        feed(&table.primary_key.to_be_bytes());
        for field in table.fields {
            feed(&field.id.to_be_bytes());
            feed(field.name.as_bytes());
            let mut shape = Vec::new();
            encode_kind(field.kind, &mut shape);
            feed(&shape);
            feed(&[u8::from(field.is_optional)]);
            feed(field.default.unwrap_or(&[]));
        }
        for index in table.indexes {
            feed(index.name.as_bytes());
            feed(&[u8::from(index.is_unique)]);
            for key in index.keys {
                feed(&key.field.to_be_bytes());
                feed(&[u8::from(key.is_multi)]);
            }
        }
        for bucket in table.buckets {
            feed(bucket.name.as_bytes());
            feed(&bucket.key.to_be_bytes());
            feed(&bucket.max_bytes.unwrap_or(u64::MAX).to_be_bytes());
        }
        for reference in table.references {
            feed(&reference.field.to_be_bytes());
            feed(reference.table.as_bytes());
            feed(reference.key.as_bytes());
            feed(&[u8::from(reference.cascade)]);
        }
    }
    hash
}

fn encode_kind(kind: crate::descriptor::FieldKind, out: &mut Vec<u8>) {
    use crate::descriptor::FieldKind;
    match kind {
        FieldKind::Bool => out.push(1),
        FieldKind::U8 => out.push(2),
        FieldKind::U16 => out.push(3),
        FieldKind::U32 => out.push(4),
        FieldKind::U64 => out.push(5),
        FieldKind::I8 => out.push(6),
        FieldKind::I16 => out.push(7),
        FieldKind::I32 => out.push(8),
        FieldKind::I64 => out.push(9),
        FieldKind::F32 => out.push(10),
        FieldKind::F64 => out.push(11),
        FieldKind::Uuid => out.push(12),
        FieldKind::Time => out.push(13),
        FieldKind::Bytes => out.push(14),
        FieldKind::Str => out.push(15),
        FieldKind::Enum => out.push(16),
        FieldKind::Struct => out.push(17),
        FieldKind::Optional(inner) => {
            out.push(18);
            encode_kind(*inner, out);
        }
        FieldKind::List(inner) => {
            out.push(19);
            encode_kind(*inner, out);
        }
        FieldKind::Vec(inner) => {
            out.push(20);
            encode_kind(*inner, out);
        }
        FieldKind::Map(key, value) => {
            out.push(21);
            encode_kind(*key, out);
            encode_kind(*value, out);
        }
    }
}

pub(crate) struct RuntimeCounters {
    pub(crate) writes: AtomicU64,
    pub(crate) commits: AtomicU64,
    pub(crate) batches: AtomicU64,
    pub(crate) max_batch: AtomicU64,
    pub(crate) rows_written: AtomicU64,
    pub(crate) rows_deleted: AtomicU64,
    pub(crate) max_queue_wait_ms: AtomicU64,
    pub(crate) open_read_snapshots: AtomicUsize,
}

impl Default for RuntimeCounters {
    fn default() -> Self {
        Self {
            writes: AtomicU64::new(0),
            commits: AtomicU64::new(0),
            batches: AtomicU64::new(0),
            max_batch: AtomicU64::new(0),
            rows_written: AtomicU64::new(0),
            rows_deleted: AtomicU64::new(0),
            max_queue_wait_ms: AtomicU64::new(0),
            open_read_snapshots: AtomicUsize::new(0),
        }
    }
}

impl RuntimeCounters {
    pub(crate) fn observe_batch(&self, size: usize) {
        self.batches.fetch_add(1, Ordering::Relaxed);
        self.max_batch.fetch_max(size as u64, Ordering::Relaxed);
    }

    pub(crate) fn observe_wait(&self, wait_ms: u64) {
        self.max_queue_wait_ms.fetch_max(wait_ms, Ordering::Relaxed);
    }
}

pub(crate) struct Gate {
    applied: AtomicU64,
    ready: std::sync::atomic::AtomicBool,
    reason: Mutex<Option<String>>,
}

impl Gate {
    pub(crate) fn new(applied: u64, is_ready: bool, reason: Option<String>) -> Self {
        Self { applied: AtomicU64::new(applied), ready: std::sync::atomic::AtomicBool::new(is_ready), reason: Mutex::new(reason) }
    }

    pub(crate) fn applied(&self) -> u64 {
        self.applied.load(Ordering::SeqCst)
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    pub(crate) fn reason(&self) -> Option<String> {
        self.reason.lock().ok().and_then(|guard| guard.clone())
    }

    pub(crate) fn set(&self, applied: u64, is_ready: bool, reason: Option<String>) {
        self.applied.store(applied, Ordering::SeqCst);
        self.ready.store(is_ready, Ordering::SeqCst);
        if let Ok(mut guard) = self.reason.lock() {
            *guard = reason;
        }
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.is_ready() {
            return Ok(());
        }
        Err(Error::SchemaDrift { reason: self.reason().unwrap_or_else(|| "the store requires migrations".to_owned()) })
    }
}

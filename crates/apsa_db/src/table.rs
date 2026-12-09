use apsa_codec::{Decode, Encode};

use crate::cursor::Cursor;
use crate::descriptor::{BucketDescriptor, IndexDescriptor, TableDescriptor};
use crate::error::{ConflictKind, Error, Result, StorageError};
use crate::internal::{bucket_counter, bucket_table, index_table, reference_table, row_counter, rows_table};
use crate::key::{KeyPart, encode_key, field_key_variants};
use crate::layout::{Layout, split_fields};
use crate::store::raw::ReaderExt as _;
use crate::store::{Deleted, Reader, WriteTx};

pub struct IndexEntry {
    pub index: u32,
    pub key: Vec<u8>,
}

pub struct ReferenceEntry {
    pub field: u32,
    pub key: Vec<u8>,
}

pub trait Table: Encode + for<'de> Decode<'de> + Sized + Send + Sync + 'static {
    type NewRow: Send + 'static;
    type Patch: Send + 'static;
    type Key: KeyPart;

    const DESCRIPTOR: TableDescriptor;

    fn key(&self) -> Self::Key;

    fn from_new(row: Self::NewRow) -> Self;

    fn apply_patch(&mut self, patch: Self::Patch) -> Result<()>;

    fn index_entries(&self) -> Result<Vec<IndexEntry>>;

    fn reference_entries(&self) -> Result<Vec<ReferenceEntry>>;
}

pub fn index_entries<R: Table>(row: &R, table: &TableDescriptor) -> Result<Vec<IndexEntry>> {
    let bytes = apsa_codec::to_vec(row);
    let (indexes, _) = layout_entries(table, &bytes, &[])?;
    Ok(indexes.into_iter().map(|(index, key)| IndexEntry { index: index as u32, key }).collect())
}

pub fn reference_entries<R: Table>(row: &R, table: &TableDescriptor) -> Result<Vec<ReferenceEntry>> {
    let bytes = apsa_codec::to_vec(row);
    let (_, references) = layout_entries(table, &bytes, &[])?;
    Ok(references.into_iter().map(|(field, key)| ReferenceEntry { field, key }).collect())
}

pub(crate) fn decode_row<R: Table>(bytes: &[u8]) -> Result<R> {
    apsa_codec::from_slice(bytes)
        .map_err(|error| Error::Storage(StorageError::Corruption { reason: format!("row decode failed: {error}") }))
}

pub fn get<R: Table>(reader: &impl Reader, table: &TableDescriptor, key: impl KeyPart) -> Result<Option<R>> {
    let key_bytes = encode_key(&key);
    match reader.lookup_bytes(&rows_table(table.name), &key_bytes)? {
        Some(bytes) => Ok(Some(decode_row(&bytes)?)),
        None => Ok(None),
    }
}

pub fn exists(reader: &impl Reader, table: &TableDescriptor, key: impl KeyPart) -> Result<bool> {
    let key_bytes = encode_key(&key);
    Ok(reader.lookup_bytes(&rows_table(table.name), &key_bytes)?.is_some())
}

pub fn count(reader: &impl Reader, table: &TableDescriptor) -> Result<u64> {
    reader.counter(&row_counter(table.name))
}

pub fn all<'a, R: Table>(reader: &'a impl Reader, table: &TableDescriptor) -> Result<Cursor<'a, R>> {
    Cursor::rows(reader, table.name)
}

pub fn insert<R: Table>(tx: &mut WriteTx<'_>, table: &TableDescriptor, new: R::NewRow) -> Result<R> {
    let row = R::from_new(new);
    let key_bytes = encode_key(&row.key());
    if tx.lookup_bytes(&rows_table(table.name), &key_bytes)?.is_some() {
        return Err(Error::Conflict(ConflictKind::DuplicatePrimaryKey { table: table.name.to_owned() }));
    }
    let row_bytes = apsa_codec::to_vec(&row);
    let (indexes, references) = layout_entries(table, &row_bytes, &key_bytes)?;
    check_unique(tx, table, &indexes)?;
    tx.put(&rows_table(table.name), key_bytes.clone(), row_bytes);
    write_entries(tx, table, &key_bytes, &indexes, &references);
    tx.add_counter(&row_counter(table.name), 1);
    Ok(row)
}

pub fn upsert<R: Table>(tx: &mut WriteTx<'_>, table: &TableDescriptor, row: &R) -> Result<()> {
    let key_bytes = encode_key(&row.key());
    let row_bytes = apsa_codec::to_vec(row);
    if let Some(old) = tx.lookup_bytes(&rows_table(table.name), &key_bytes)? {
        remove_entries(tx, table, &key_bytes, &old)?;
    }
    let (indexes, references) = layout_entries(table, &row_bytes, &key_bytes)?;
    check_unique(tx, table, &indexes)?;
    let is_new = tx.lookup_bytes(&rows_table(table.name), &key_bytes)?.is_none();
    tx.put(&rows_table(table.name), key_bytes.clone(), row_bytes);
    write_entries(tx, table, &key_bytes, &indexes, &references);
    if is_new {
        tx.add_counter(&row_counter(table.name), 1);
    }
    Ok(())
}

pub fn patch<R: Table>(tx: &mut WriteTx<'_>, table: &TableDescriptor, key: impl KeyPart, patch: R::Patch) -> Result<R> {
    let key_bytes = encode_key(&key);
    let Some(bytes) = tx.lookup_bytes(&rows_table(table.name), &key_bytes)? else {
        return Err(Error::NotFound);
    };
    let mut row = decode_row::<R>(&bytes)?;
    row.apply_patch(patch)?;
    if encode_key(&row.key()) != key_bytes {
        return Err(Error::InvalidInput { reason: "a patch cannot change the primary key".to_owned() });
    }
    let row_bytes = apsa_codec::to_vec(&row);
    remove_entries(tx, table, &key_bytes, &bytes)?;
    let (indexes, references) = layout_entries(table, &row_bytes, &key_bytes)?;
    check_unique(tx, table, &indexes)?;
    tx.put(&rows_table(table.name), key_bytes.clone(), row_bytes);
    write_entries(tx, table, &key_bytes, &indexes, &references);
    Ok(row)
}

pub fn delete(tx: &mut WriteTx<'_>, table: &TableDescriptor, key: impl KeyPart) -> Result<Deleted> {
    let key_bytes = encode_key(&key);
    if tx.lookup_bytes(&rows_table(table.name), &key_bytes)?.is_none() {
        return Err(Error::NotFound);
    }
    let mut visited = std::collections::BTreeSet::new();
    let cascaded = delete_row(tx, table, &key_bytes, &mut visited)?;
    Ok(Deleted { rows: 1, cascaded })
}

pub fn find<'a, R: Table>(
    reader: &'a impl Reader,
    table: &TableDescriptor,
    index: &IndexDescriptor,
    prefix: &impl KeyPart,
) -> Result<Cursor<'a, R>> {
    let position = index_position(table, index.name)?;
    let prefix = encode_key(prefix);
    let prefix_parts = if index.keys.len() > 1 { index.keys.len() - 1 } else { index.keys.len() };
    let layout = Layout::from_table(table);
    let remaining =
        index.keys.iter().skip(prefix_parts).filter_map(|key| layout.field(key.field).map(|field| field.kind.clone())).collect();
    Cursor::index(reader, table.name, position, prefix, remaining)
}

pub fn find_one<R: Table>(
    reader: &impl Reader,
    table: &TableDescriptor,
    index: &IndexDescriptor,
    keys: &impl KeyPart,
) -> Result<Option<R>> {
    index_position(table, index.name)?;
    let prefix = encode_key(keys);
    let name = index_table(table.name, index.name);
    let mut scan = reader.scan_bytes(&name, std::ops::Bound::Included(prefix.clone()), std::ops::Bound::Unbounded, false)?;
    let Some(item) = scan.next() else {
        return Ok(None);
    };
    let (key, _value) = item?;
    if !key.starts_with(&prefix) {
        return Ok(None);
    }
    let primary =
        key.get(prefix.len()..).ok_or_else(|| Error::Storage(StorageError::Corruption { reason: "index key is too short".to_owned() }))?;
    match reader.lookup_bytes(&rows_table(table.name), primary)? {
        Some(bytes) => Ok(Some(decode_row(&bytes)?)),
        None => Ok(None),
    }
}

pub fn bucket_get(reader: &impl Reader, table: &TableDescriptor, bucket: &BucketDescriptor, key: &impl KeyPart) -> Result<Option<Vec<u8>>> {
    let key_bytes = encode_key(key);
    reader.lookup_bytes(&bucket_table(table.name, bucket.name), &key_bytes)
}

pub fn bucket_put(
    tx: &mut WriteTx<'_>,
    table: &TableDescriptor,
    bucket: &BucketDescriptor,
    key: &impl KeyPart,
    bytes: &[u8],
) -> Result<()> {
    if let Some(max) = bucket.max_bytes
        && bytes.len() as u64 > max
    {
        return Err(Error::InvalidInput { reason: format!("bucket `{}` accepts at most {max} bytes", bucket.name) });
    }
    let key_bytes = encode_key(key);
    let name = bucket_table(table.name, bucket.name);
    let is_new = tx.lookup_bytes(&name, &key_bytes)?.is_none();
    tx.put(&name, key_bytes, bytes.to_vec());
    if is_new {
        tx.add_counter(&bucket_counter(table.name, bucket.name), 1);
    }
    Ok(())
}

pub fn bucket_delete(tx: &mut WriteTx<'_>, table: &TableDescriptor, bucket: &BucketDescriptor, key: &impl KeyPart) -> Result<bool> {
    let key_bytes = encode_key(key);
    let name = bucket_table(table.name, bucket.name);
    if tx.lookup_bytes(&name, &key_bytes)?.is_none() {
        return Ok(false);
    }
    tx.remove(&name, &key_bytes);
    tx.add_counter(&bucket_counter(table.name, bucket.name), -1);
    Ok(true)
}

pub fn bucket_count(reader: &impl Reader, table: &TableDescriptor, bucket: &BucketDescriptor) -> Result<u64> {
    reader.counter(&bucket_counter(table.name, bucket.name))
}

fn index_position(table: &TableDescriptor, name: &str) -> Result<u32> {
    table
        .indexes
        .iter()
        .position(|index| index.name == name)
        .and_then(|position| u32::try_from(position).ok())
        .ok_or_else(|| Error::InvalidInput { reason: format!("unknown index `{name}` on table `{}`", table.name) })
}

fn check_unique(tx: &WriteTx<'_>, table: &TableDescriptor, indexes: &[(usize, Vec<u8>)]) -> Result<()> {
    for (position, prefix) in indexes {
        let Some(index) = table.indexes.get(*position) else {
            continue;
        };
        if !index.is_unique {
            continue;
        }
        let name = index_table(table.name, index.name);
        let mut scan = tx.scan_bytes(&name, std::ops::Bound::Included(prefix.clone()), std::ops::Bound::Unbounded, false)?;
        if let Some(item) = scan.next() {
            let (key, _) = item?;
            if key.starts_with(prefix) {
                return Err(Error::Conflict(ConflictKind::UniqueViolation { table: table.name.to_owned(), index: index.name.to_owned() }));
            }
        }
    }
    Ok(())
}

fn write_entries(
    tx: &mut WriteTx<'_>,
    table: &TableDescriptor,
    primary: &[u8],
    indexes: &[(usize, Vec<u8>)],
    references: &[(u32, Vec<u8>)],
) {
    for (position, prefix) in indexes {
        let Some(index) = table.indexes.get(*position) else {
            continue;
        };
        let mut key = prefix.clone();
        key.extend_from_slice(primary);
        tx.put(&index_table(table.name, index.name), key, Vec::new());
    }
    for (field, reference) in references {
        let mut key = reference.clone();
        key.extend_from_slice(primary);
        tx.put(&reference_table(table.name, *field), key, Vec::new());
    }
}

fn remove_entries(tx: &mut WriteTx<'_>, table: &TableDescriptor, primary: &[u8], row: &[u8]) -> Result<()> {
    let (indexes, references) = layout_entries(table, row, primary)?;
    for (position, prefix) in indexes {
        let Some(index) = table.indexes.get(position) else {
            continue;
        };
        let mut key = prefix;
        key.extend_from_slice(primary);
        tx.remove(&index_table(table.name, index.name), &key);
    }
    for (field, reference) in references {
        let mut key = reference;
        key.extend_from_slice(primary);
        tx.remove(&reference_table(table.name, field), &key);
    }
    Ok(())
}

type IndexEntries = Vec<(usize, Vec<u8>)>;
type ReferenceEntries = Vec<(u32, Vec<u8>)>;

pub(crate) fn layout_entries(table: &TableDescriptor, row: &[u8], _primary: &[u8]) -> Result<(IndexEntries, ReferenceEntries)> {
    let layout = Layout::from_table(table);
    let fields = split_fields(&layout, row)?;
    let mut indexes = Vec::new();
    for (position, index) in table.indexes.iter().enumerate() {
        let mut combinations: Vec<Vec<u8>> = vec![Vec::new()];
        let mut skip = false;
        for key in index.keys {
            let field = layout
                .field(key.field)
                .ok_or_else(|| Error::Migration { reason: format!("index `{}` references field {}", index.name, key.field) })?;
            let Some(value) = fields.iter().find(|value| value.id == key.field && value.present) else {
                skip = true;
                break;
            };
            let variants = field_key_variants(&field.kind, &value.bytes)?;
            if variants.is_empty() {
                skip = true;
                break;
            }
            let mut next = Vec::new();
            for prefix in &combinations {
                for variant in &variants {
                    let mut extended = prefix.clone();
                    extended.extend_from_slice(variant);
                    next.push(extended);
                }
            }
            combinations = next;
        }
        if skip {
            continue;
        }
        for prefix in combinations {
            indexes.push((position, prefix));
        }
    }
    let mut references = Vec::new();
    for reference in table.references {
        let field = layout
            .field(reference.field)
            .ok_or_else(|| Error::Migration { reason: format!("reference targets field {}", reference.field) })?;
        let Some(value) = fields.iter().find(|value| value.id == reference.field && value.present) else {
            continue;
        };
        for variant in field_key_variants(&field.kind, &value.bytes)? {
            references.push((reference.field, variant));
        }
    }
    Ok((indexes, references))
}

fn delete_row(
    tx: &mut WriteTx<'_>,
    table: &TableDescriptor,
    primary: &[u8],
    visited: &mut std::collections::BTreeSet<(String, Vec<u8>)>,
) -> Result<u64> {
    if !visited.insert((table.name.to_owned(), primary.to_vec())) {
        return Ok(0);
    }
    let Some(row) = tx.lookup_bytes(&rows_table(table.name), primary)? else {
        return Ok(0);
    };
    remove_entries(tx, table, primary, &row)?;
    tx.remove(&rows_table(table.name), primary);
    tx.add_counter(&row_counter(table.name), -1);
    let layout = Layout::from_table(table);
    let row_fields = split_fields(&layout, &row)?;
    for bucket in table.buckets {
        let name = bucket_table(table.name, bucket.name);
        let Some(field) = layout.field(bucket.key) else {
            continue;
        };
        let Some(value) = row_fields.iter().find(|value| value.id == bucket.key && value.present) else {
            continue;
        };
        let Some(key) = field_key_variants(&field.kind, &value.bytes)?.into_iter().next() else {
            continue;
        };
        if tx.lookup_bytes(&name, &key)?.is_some() {
            tx.remove(&name, &key);
            tx.add_counter(&bucket_counter(table.name, bucket.name), -1);
        }
    }
    let schema = tx.schema();
    let mut cascaded = 0u64;
    for child in schema.tables {
        for reference in child.references {
            if reference.table != table.name || !reference.cascade {
                continue;
            }
            let name = reference_table(child.name, reference.field);
            let scan = tx.scan_bytes(&name, std::ops::Bound::Included(primary.to_vec()), std::ops::Bound::Unbounded, false)?;
            let mut children = Vec::new();
            for item in scan {
                let (key, _) = item?;
                if !key.starts_with(primary) {
                    break;
                }
                let child_key = key.get(primary.len()..).unwrap_or(&[]).to_vec();
                children.push(child_key);
            }
            for child_key in children {
                if tx.lookup_bytes(&rows_table(child.name), &child_key)?.is_none() {
                    tx.remove(&name, &{
                        let mut key = primary.to_vec();
                        key.extend_from_slice(&child_key);
                        key
                    });
                    continue;
                }
                cascaded += 1 + delete_row(tx, child, &child_key, visited)?;
                let mut key = primary.to_vec();
                key.extend_from_slice(&child_key);
                tx.remove(&name, &key);
            }
        }
    }
    Ok(cascaded)
}

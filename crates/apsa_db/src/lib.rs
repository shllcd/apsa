mod backup;
mod cursor;
mod descriptor;
mod error;
mod internal;
mod key;
mod layout;
mod migrate;
mod queue;
mod store;
mod table;

pub use apsa_core::Shutdown;
pub use async_executor::Executor;
pub use backup::{backup, compact, verify};
pub use cursor::{ControlFlow, Cursor, CursorToken, Page};
pub use descriptor::{
    BucketDescriptor, FieldDescriptor, FieldKind, IndexDescriptor, IndexKeyDescriptor, JobDescriptor, QueueDescriptor, ReferenceDescriptor,
    STORE_FORMAT_VERSION, SchemaDescriptor, TableDescriptor,
};
pub use error::{ConflictKind, Error, Result, StorageError};
pub use key::{KeyPart, encode_key};
pub use migrate::{Migration, MigrationStatus, MigrationTx, Migrator, RawRow};
pub use queue::{
    Job, JobCx, JobError, JobId, JobResult, OnExisting, Priority, PushOptions, PushOutcome, QueueHealth, QueuePayload, QueueRunner,
    QueueWorker, Worker, purge_failed, push, push_with, queue_health,
};
pub use store::{Counters, Deleted, OpenMode, OpenOptions, ReadTx, Reader, Store, WriteFuture, WriteTx};
pub use table::{
    IndexEntry, ReferenceEntry, Table, all, bucket_count, bucket_delete, bucket_get, bucket_put, count, delete, exists, find, find_one,
    get, index_entries, insert, patch, reference_entries, upsert,
};

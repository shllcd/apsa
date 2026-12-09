use std::collections::BTreeMap;
use std::future::Future;
use std::ops::Bound;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};

use async_lock::Semaphore;
use async_lock::futures::AcquireArc;
use event_listener::{Event, EventListener};
use redb::{ConcurrencyMode, Database, Durability, ReadOnlyDatabase, ReadTransaction, ReadableDatabase, ReadableTable, WriteTransaction};

use crate::descriptor::{STORE_FORMAT_VERSION, SchemaDescriptor};
use crate::error::{Error, Result, StorageError};
use crate::internal::{
    APPLIED_VERSION_KEY, COUNTERS_TABLE, DdlOp, FORMAT_VERSION_KEY, Gate, JOB_SEQUENCE_KEY, META_TABLE, Overlay, RuntimeCounters, Scan,
    base_get, base_scan, bytes_table, decode_u64, encode_u64, fingerprint, read_meta_bytes, read_meta_u64,
};
use crate::layout::Layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    Writer,
    Reader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenOptions {
    pub cache_bytes: usize,
    pub max_batch_size: usize,
    pub batch_delay_ms: u64,
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self { cache_bytes: 64 * 1024 * 1024, max_batch_size: 128, batch_delay_ms: 2 }
    }
}

impl OpenOptions {
    fn validate(&self) -> Result<()> {
        if self.cache_bytes == 0 {
            return Err(Error::InvalidInput { reason: "cache_bytes must be greater than zero".to_owned() });
        }
        if self.max_batch_size == 0 || self.max_batch_size > 4096 {
            return Err(Error::InvalidInput { reason: "max_batch_size must be between 1 and 4096".to_owned() });
        }
        if self.batch_delay_ms > 1000 {
            return Err(Error::InvalidInput { reason: "batch_delay_ms must not exceed 1000".to_owned() });
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub writes: u64,
    pub commits: u64,
    pub batches: u64,
    pub max_batch_size: u64,
    pub rows_written: u64,
    pub rows_deleted: u64,
    pub max_queue_wait_ms: u64,
    pub open_read_snapshots: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Deleted {
    pub rows: u64,
    pub cascaded: u64,
}

pub mod raw {
    use std::ops::Bound;

    use crate::error::Result;

    pub use crate::internal::Scan;

    pub trait ReaderExt {
        fn lookup_bytes(&self, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>>;

        fn scan_bytes(&self, table: &str, lower: Bound<Vec<u8>>, upper: Bound<Vec<u8>>, reverse: bool) -> Result<Scan<'_>>;

        fn counter(&self, name: &str) -> Result<u64>;
    }
}

pub(crate) mod sealed {
    pub trait Sealed {}
}

pub trait Reader: raw::ReaderExt + sealed::Sealed {}

enum Backend {
    Writer(Arc<Database>),
    Reader(Arc<ReadOnlyDatabase>),
}

impl Backend {
    fn begin_read(&self) -> Result<ReadTransaction> {
        match self {
            Self::Writer(database) => database.begin_read().map_err(StorageError::from).map_err(Error::from),
            Self::Reader(database) => database.begin_read().map_err(StorageError::from).map_err(Error::from),
        }
    }

    fn begin_write(&self) -> Result<WriteTransaction> {
        match self {
            Self::Writer(database) => database.begin_write().map_err(StorageError::from).map_err(Error::from),
            Self::Reader(_) => Err(Error::ReadOnly),
        }
    }
}

pub(crate) struct StoreInner {
    backend: Backend,
    schema: &'static SchemaDescriptor,
    mode: OpenMode,
    fingerprint: u64,
    gate: Arc<Gate>,
    counters: Arc<RuntimeCounters>,
    permits: Arc<Semaphore>,
    submissions: Arc<SenderSlot>,
    writer: Mutex<Option<WriterHandle>>,
    path: PathBuf,
    closed: AtomicBool,
}

struct SenderSlot {
    sender: Mutex<Option<Sender<Submission>>>,
}

impl SenderSlot {
    fn send(&self, submission: Submission) -> bool {
        let guard = match self.sender.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poison(poisoned),
        };
        guard.as_ref().is_some_and(|sender| sender.send(submission).is_ok())
    }

    fn close(&self) {
        let mut guard = match self.sender.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poison(poisoned),
        };
        guard.take();
    }
}

struct WriterHandle {
    join: Option<std::thread::JoinHandle<()>>,
}

impl Drop for StoreInner {
    fn drop(&mut self) {
        self.shutdown_writer().ok();
    }
}

impl StoreInner {
    fn shutdown_writer(&self) -> Result<()> {
        let handle = match self.writer.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poison(poisoned).take(),
        };
        let Some(mut handle) = handle else {
            self.submissions.close();
            return Ok(());
        };
        self.submissions.close();
        if let Some(join) = handle.join.take() {
            join.join().map_err(|_| Error::Panicked)?;
        }
        Ok(())
    }
}

fn poison<T>(poisoned: std::sync::PoisonError<MutexGuard<'_, T>>) -> MutexGuard<'_, T> {
    poisoned.into_inner()
}

pub(crate) struct Submission {
    pub(crate) run: Box<dyn FnOnce(&mut WriteTx<'_>) -> bool + Send>,
    pub(crate) deliver: Arc<dyn Deliver>,
    pub(crate) enqueued: std::time::Instant,
}

pub(crate) trait Deliver: Send + Sync {
    fn finish(&self);
    fn fail_commit(&self, error: &Error);
}

struct CompletionState<R, E> {
    pending: Option<std::result::Result<R, E>>,
    done: Option<std::result::Result<R, E>>,
}

struct TypedCompletion<R, E> {
    event: Event,
    state: Mutex<CompletionState<R, E>>,
}

impl<R, E> TypedCompletion<R, E> {
    fn new() -> Self {
        Self { event: Event::new(), state: Mutex::new(CompletionState { pending: None, done: None }) }
    }

    fn set(&self, result: std::result::Result<R, E>)
    where
        R: Send,
        E: Send,
    {
        let mut state = self.lock();
        state.pending = Some(result);
    }

    fn lock(&self) -> MutexGuard<'_, CompletionState<R, E>> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poison(poisoned),
        }
    }

    fn take_done(&self) -> Option<std::result::Result<R, E>> {
        self.lock().done.take()
    }
}

impl<R, E> Deliver for TypedCompletion<R, E>
where
    R: Send,
    E: From<Error> + Send,
{
    fn finish(&self) {
        let mut state = self.lock();
        state.done = state.pending.take();
        drop(state);
        self.event.notify(usize::MAX);
    }

    fn fail_commit(&self, error: &Error) {
        let mut state = self.lock();
        state.pending = None;
        state.done = Some(Err(E::from(error.clone())));
        drop(state);
        self.event.notify(usize::MAX);
    }
}

pub struct WriteFuture<R, E> {
    submissions: Option<Arc<SenderSlot>>,
    submission: Option<Submission>,
    permits: Option<Arc<Semaphore>>,
    acquire: Option<Pin<Box<AcquireArc>>>,
    _permit: Option<async_lock::SemaphoreGuardArc>,
    completion: Arc<TypedCompletion<R, E>>,
    listener: Option<EventListener>,
    submitted: bool,
    timeout_ms: Option<u64>,
    timer: Option<Pin<Box<async_io::Timer>>>,
    ready: Option<std::result::Result<R, E>>,
}

impl<R, E> Unpin for WriteFuture<R, E> {}

impl<R, E> WriteFuture<R, E> {
    fn ready(result: std::result::Result<R, E>) -> Self {
        Self {
            submissions: None,
            submission: None,
            permits: None,
            acquire: None,
            _permit: None,
            completion: Arc::new(TypedCompletion::new()),
            listener: None,
            submitted: true,
            timeout_ms: None,
            timer: None,
            ready: Some(result),
        }
    }
}

impl<R, E> Future for WriteFuture<R, E>
where
    R: Send,
    E: From<Error> + Send,
{
    type Output = std::result::Result<R, E>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        if let Some(result) = this.ready.take() {
            return Poll::Ready(result);
        }
        if let Some(result) = this.completion.take_done() {
            return Poll::Ready(result);
        }
        if let Some(timeout_ms) = this.timeout_ms {
            if this.timer.is_none() {
                this.timer = Some(Box::pin(async_io::Timer::after(std::time::Duration::from_millis(timeout_ms))));
            }
            if let Some(timer) = this.timer.as_mut()
                && timer.as_mut().poll(cx).is_ready()
            {
                return Poll::Ready(Err(Error::WriteTimeout.into()));
            }
        }
        if !this.submitted {
            if this.acquire.is_none() {
                let Some(permits) = &this.permits else {
                    return Poll::Ready(Err(Error::Storage(StorageError::WriterStopped).into()));
                };
                this.acquire = Some(Box::pin(permits.clone().acquire_arc()));
            }
            let acquired = match this.acquire.as_mut() {
                Some(acquire) => acquire.as_mut().poll(cx),
                None => return Poll::Ready(Err(Error::Storage(StorageError::WriterStopped).into())),
            };
            match acquired {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(guard) => this._permit = Some(guard),
            }
            this.acquire = None;
            let Some(submission) = this.submission.take() else {
                return Poll::Ready(Err(Error::Storage(StorageError::WriterStopped).into()));
            };
            let sent = match &this.submissions {
                Some(slot) => slot.send(submission),
                None => false,
            };
            this.submitted = true;
            if !sent {
                return Poll::Ready(Err(Error::Storage(StorageError::WriterStopped).into()));
            }
        }
        if let Some(result) = this.completion.take_done() {
            return Poll::Ready(result);
        }
        if this.listener.is_none() {
            this.listener = Some(this.completion.event.listen());
        }
        if let Some(listener) = this.listener.as_mut()
            && Pin::new(listener).poll(cx).is_ready()
        {
            this.listener = None;
            return Poll::Ready(this.completion.take_done().unwrap_or_else(|| Err(Error::Storage(StorageError::WriterStopped).into())));
        }
        if let Some(result) = this.completion.take_done() {
            return Poll::Ready(result);
        }
        Poll::Pending
    }
}

#[derive(Clone)]
pub struct Store {
    inner: Arc<StoreInner>,
}

impl Store {
    pub fn open_writer(path: impl AsRef<Path>, schema: &'static SchemaDescriptor, options: OpenOptions) -> Result<Self> {
        options.validate()?;
        let path = path.as_ref().to_path_buf();
        let mut builder = Database::builder();
        builder.set_cache_size(options.cache_bytes);
        builder.set_concurrency_mode(ConcurrencyMode::MultiWriter);
        let database = builder.create(&path).map_err(StorageError::from)?;
        Self::finish_open(Backend::Writer(Arc::new(database)), path, schema, options, OpenMode::Writer)
    }

    pub fn open_reader(path: impl AsRef<Path>, schema: &'static SchemaDescriptor, options: OpenOptions) -> Result<Self> {
        options.validate()?;
        let path = path.as_ref().to_path_buf();
        let mut builder = Database::builder();
        builder.set_cache_size(options.cache_bytes);
        builder.set_concurrency_mode(ConcurrencyMode::MultiWriter);
        let database = builder.open_read_only(&path).map_err(StorageError::from)?;
        Self::finish_open(Backend::Reader(Arc::new(database)), path, schema, options, OpenMode::Reader)
    }

    fn finish_open(
        backend: Backend,
        path: PathBuf,
        schema: &'static SchemaDescriptor,
        options: OpenOptions,
        mode: OpenMode,
    ) -> Result<Self> {
        if schema.format_version != STORE_FORMAT_VERSION {
            return Err(Error::SchemaDrift { reason: format!("schema format version {} is not supported", schema.format_version) });
        }
        let current_fingerprint = fingerprint(schema);
        let read = backend.begin_read()?;
        let format_version = read_meta_u64(&read, FORMAT_VERSION_KEY)?;
        match format_version {
            None => {
                if mode == OpenMode::Reader {
                    return Err(Error::SchemaDrift { reason: "the store file is not initialised".to_owned() });
                }
                let write = backend.begin_write()?;
                {
                    let mut meta = write.open_table(bytes_table(META_TABLE)).map_err(StorageError::from)?;
                    meta.insert(FORMAT_VERSION_KEY.as_bytes(), encode_u64(u64::from(STORE_FORMAT_VERSION)).as_slice())
                        .map_err(StorageError::from)?;
                    meta.insert(APPLIED_VERSION_KEY.as_bytes(), encode_u64(0).as_slice()).map_err(StorageError::from)?;
                    meta.insert(JOB_SEQUENCE_KEY.as_bytes(), encode_u64(0).as_slice()).map_err(StorageError::from)?;
                    meta.insert(crate::internal::FINGERPRINT_KEY.as_bytes(), current_fingerprint.to_be_bytes().as_slice())
                        .map_err(StorageError::from)?;
                }
                write.commit().map_err(StorageError::from)?;
            }
            Some(version) if version != u64::from(STORE_FORMAT_VERSION) => {
                return Err(Error::SchemaDrift { reason: format!("store format version {version} is not supported by this binary") });
            }
            Some(_) => {}
        }
        let read = backend.begin_read()?;
        let applied = read_meta_u64(&read, APPLIED_VERSION_KEY)?.unwrap_or(0);
        let stored_fingerprint =
            read_meta_bytes(&read, crate::internal::FINGERPRINT_KEY)?.and_then(|bytes| decode_u64(&bytes)).unwrap_or(0);
        if applied > schema.latest_migration {
            return Err(Error::SchemaDrift {
                reason: format!("store has migration {applied} but this binary knows {}", schema.latest_migration),
            });
        }
        let is_ready = if applied == schema.latest_migration {
            if stored_fingerprint != current_fingerprint {
                return Err(Error::SchemaDrift { reason: "the stored schema fingerprint does not match this binary".to_owned() });
            }
            true
        } else {
            false
        };
        if applied == schema.latest_migration {
            Self::validate_layouts(&read, schema)?;
        }
        drop(read);
        let reason = if is_ready { None } else { Some(format!("migrations {}..={} are pending", applied + 1, schema.latest_migration)) };
        let gate = Arc::new(Gate::new(applied, is_ready, reason));
        let counters = Arc::new(RuntimeCounters::default());
        let permits = Arc::new(Semaphore::new(options.max_batch_size));
        let submissions = Arc::new(SenderSlot { sender: Mutex::new(None) });
        let mut inner = StoreInner {
            submissions: Arc::clone(&submissions),
            writer: Mutex::new(None),
            backend,
            schema,
            mode,
            fingerprint: current_fingerprint,
            gate: gate.clone(),
            counters: counters.clone(),
            permits,
            path,
            closed: AtomicBool::new(false),
        };
        if mode == OpenMode::Writer {
            let Backend::Writer(database) = &inner.backend else {
                return Err(Error::ReadOnly);
            };
            let (sender, receiver) = channel();
            if let Ok(mut guard) = submissions.sender.lock() {
                *guard = Some(sender);
            }
            let thread_database = Arc::clone(database);
            let thread_gate = gate.clone();
            let thread_counters = counters.clone();
            let batch_delay_ms = options.batch_delay_ms;
            let max_batch_size = options.max_batch_size;
            let join = std::thread::Builder::new()
                .name("apsa-db-writer".to_owned())
                .spawn(move || {
                    writer_loop(thread_database, receiver, schema, thread_gate, thread_counters, max_batch_size, batch_delay_ms);
                })
                .map_err(StorageError::from)?;
            inner.writer = Mutex::new(Some(WriterHandle { join: Some(join) }));
        }
        Ok(Self { inner: Arc::new(inner) })
    }

    fn validate_layouts(read: &ReadTransaction, schema: &SchemaDescriptor) -> Result<()> {
        for table in schema.tables {
            let key = crate::internal::layout_key(table.name);
            let stored = base_get(read, META_TABLE, &key)?;
            let Some(bytes) = stored else {
                continue;
            };
            let layout = Layout::decode(&bytes)?;
            let expected = Layout::from_table(table);
            if layout != expected {
                return Err(Error::SchemaDrift { reason: format!("stored layout for `{}` does not match this schema", table.name) });
            }
        }
        Ok(())
    }

    pub fn read<R>(&self, run: impl FnOnce(&ReadTx<'_>) -> Result<R>) -> Result<R> {
        self.inner.gate.check()?;
        let read = self.inner.backend.begin_read()?;
        let tx = ReadTx::new(&read, self.inner.counters.clone());
        run(&tx)
    }

    pub fn try_read<R, E>(&self, run: impl FnOnce(&ReadTx<'_>) -> std::result::Result<R, E>) -> std::result::Result<R, E>
    where
        E: From<Error>,
    {
        self.inner.gate.check().map_err(E::from)?;
        let read = self.inner.backend.begin_read().map_err(E::from)?;
        let tx = ReadTx::new(&read, self.inner.counters.clone());
        run(&tx)
    }

    pub fn write<F, R>(&self, run: F) -> WriteFuture<R, Error>
    where
        F: FnOnce(&mut WriteTx<'_>) -> Result<R> + Send + 'static,
        R: Send + 'static,
    {
        self.submit(run, None, false)
    }

    pub fn try_write<F, R, E>(&self, run: F) -> WriteFuture<R, E>
    where
        F: FnOnce(&mut WriteTx<'_>) -> std::result::Result<R, E> + Send + 'static,
        R: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        self.submit(run, None, false)
    }

    pub fn write_with_timeout_ms<F, R>(&self, timeout_ms: u64, run: F) -> WriteFuture<R, Error>
    where
        F: FnOnce(&mut WriteTx<'_>) -> Result<R> + Send + 'static,
        R: Send + 'static,
    {
        self.submit(run, Some(timeout_ms), false)
    }

    pub(crate) fn write_unchecked<F, R, E>(&self, run: F) -> WriteFuture<R, E>
    where
        F: FnOnce(&mut WriteTx<'_>) -> std::result::Result<R, E> + Send + 'static,
        R: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        self.submit(run, None, true)
    }

    fn submit<F, R, E>(&self, run: F, timeout_ms: Option<u64>, allow_gated: bool) -> WriteFuture<R, E>
    where
        F: FnOnce(&mut WriteTx<'_>) -> std::result::Result<R, E> + Send + 'static,
        R: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        if let Err(error) = self.ready_for_write(allow_gated) {
            return WriteFuture::ready(Err(error.into()));
        }
        if self.inner.closed.load(Ordering::SeqCst) {
            return WriteFuture::ready(Err(Error::Storage(StorageError::Closed).into()));
        }
        let completion = Arc::new(TypedCompletion::new());
        let pending = Arc::clone(&completion);
        let boxed = Box::new(move |tx: &mut WriteTx<'_>| {
            let result = catch_unwind(AssertUnwindSafe(|| run(tx)));
            match result {
                Ok(Ok(value)) => {
                    pending.set(Ok(value));
                    true
                }
                Ok(Err(error)) => {
                    pending.set(Err(error));
                    false
                }
                Err(_) => {
                    pending.set(Err(Error::Panicked.into()));
                    false
                }
            }
        });
        self.inner.counters.writes.fetch_add(1, Ordering::Relaxed);
        WriteFuture {
            submissions: Some(Arc::clone(&self.inner.submissions)),
            submission: Some(Submission { run: boxed, deliver: completion.clone(), enqueued: std::time::Instant::now() }),
            permits: Some(self.inner.permits.clone()),
            acquire: None,
            _permit: None,
            completion,
            listener: None,
            submitted: false,
            timeout_ms,
            timer: None,
            ready: None,
        }
    }

    fn ready_for_write(&self, allow_gated: bool) -> Result<()> {
        if self.inner.mode == OpenMode::Reader {
            return Err(Error::ReadOnly);
        }
        if self.inner.closed.load(Ordering::SeqCst) {
            return Err(Error::Storage(StorageError::Closed));
        }
        if allow_gated {
            return Ok(());
        }
        self.inner.gate.check()
    }

    pub fn backup(&self, dest: impl AsRef<Path>) -> Result<()> {
        crate::backup::backup(&self.inner.path, dest.as_ref())
    }

    #[must_use]
    pub fn counters(&self) -> Counters {
        let counters = &self.inner.counters;
        Counters {
            writes: counters.writes.load(Ordering::Relaxed),
            commits: counters.commits.load(Ordering::Relaxed),
            batches: counters.batches.load(Ordering::Relaxed),
            max_batch_size: counters.max_batch.load(Ordering::Relaxed),
            rows_written: counters.rows_written.load(Ordering::Relaxed),
            rows_deleted: counters.rows_deleted.load(Ordering::Relaxed),
            max_queue_wait_ms: counters.max_queue_wait_ms.load(Ordering::Relaxed),
            open_read_snapshots: counters.open_read_snapshots.load(Ordering::Relaxed),
        }
    }

    pub fn flush(&self) -> WriteFuture<(), Error> {
        self.write(|_| Ok(()))
    }

    #[must_use]
    pub fn is_reader(&self) -> bool {
        self.inner.mode == OpenMode::Reader
    }

    #[must_use]
    pub fn is_gated(&self) -> bool {
        !self.inner.gate.is_ready()
    }

    pub fn close(&self) -> Result<()> {
        self.inner.closed.store(true, Ordering::SeqCst);
        self.inner.shutdown_writer()
    }

    pub(crate) fn schema(&self) -> &'static SchemaDescriptor {
        self.inner.schema
    }

    pub(crate) fn path(&self) -> &Path {
        &self.inner.path
    }

    pub(crate) fn fingerprint(&self) -> u64 {
        self.inner.fingerprint
    }

    pub(crate) fn begin_read(&self) -> Result<ReadTransaction> {
        self.inner.backend.begin_read()
    }

    pub(crate) fn set_gate(&self, applied: u64, is_ready: bool, reason: Option<String>) {
        self.inner.gate.set(applied, is_ready, reason);
    }
}

impl sealed::Sealed for Store {}
impl Reader for Store {}

impl raw::ReaderExt for Store {
    fn lookup_bytes(&self, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.inner.gate.check()?;
        let read = self.inner.backend.begin_read()?;
        base_get(&read, table, key)
    }

    fn scan_bytes(&self, table: &str, lower: Bound<Vec<u8>>, upper: Bound<Vec<u8>>, reverse: bool) -> Result<Scan<'_>> {
        self.inner.gate.check()?;
        let read = self.inner.backend.begin_read()?;
        let base = base_scan(&read, table, lower, upper, reverse)?;
        Ok(Scan::new(base, Vec::new(), reverse))
    }

    fn counter(&self, name: &str) -> Result<u64> {
        self.inner.gate.check()?;
        let read = self.inner.backend.begin_read()?;
        Ok(base_get(&read, COUNTERS_TABLE, name.as_bytes())?.and_then(|bytes| decode_u64(&bytes)).unwrap_or(0))
    }
}

pub struct ReadTx<'a> {
    txn: &'a ReadTransaction,
    counters: Arc<RuntimeCounters>,
}

impl Drop for ReadTx<'_> {
    fn drop(&mut self) {
        self.counters.open_read_snapshots.fetch_sub(1, Ordering::Relaxed);
    }
}

impl<'a> ReadTx<'a> {
    pub(crate) fn new(txn: &'a ReadTransaction, counters: Arc<RuntimeCounters>) -> Self {
        counters.open_read_snapshots.fetch_add(1, Ordering::Relaxed);
        Self { txn, counters }
    }
}

impl sealed::Sealed for ReadTx<'_> {}
impl Reader for ReadTx<'_> {}

impl raw::ReaderExt for ReadTx<'_> {
    fn lookup_bytes(&self, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
        base_get(self.txn, table, key)
    }

    fn scan_bytes(&self, table: &str, lower: Bound<Vec<u8>>, upper: Bound<Vec<u8>>, reverse: bool) -> Result<Scan<'_>> {
        let base = base_scan(self.txn, table, lower, upper, reverse)?;
        Ok(Scan::new(base, Vec::new(), reverse))
    }

    fn counter(&self, name: &str) -> Result<u64> {
        Ok(base_get(self.txn, COUNTERS_TABLE, name.as_bytes())?.and_then(|bytes| decode_u64(&bytes)).unwrap_or(0))
    }
}

pub struct WriteTx<'a> {
    base: &'a ReadTransaction,
    batch: &'a Overlay,
    own: Overlay,
    schema: &'static SchemaDescriptor,
}

impl<'a> WriteTx<'a> {
    pub(crate) fn new(base: &'a ReadTransaction, batch: &'a Overlay, schema: &'static SchemaDescriptor) -> Self {
        Self { base, batch, own: Overlay::default(), schema }
    }

    pub(crate) fn into_overlay(self) -> Overlay {
        self.own
    }

    pub(crate) fn base(&self) -> &'a ReadTransaction {
        self.base
    }

    pub(crate) fn batch(&self) -> &'a Overlay {
        self.batch
    }

    pub(crate) fn absorb(&mut self, overlay: Overlay) {
        self.own.absorb(overlay);
    }

    pub(crate) fn schema(&self) -> &'static SchemaDescriptor {
        self.schema
    }

    pub(crate) fn put(&mut self, table: &str, key: Vec<u8>, value: Vec<u8>) {
        self.own.put(table, key, value);
    }

    pub(crate) fn remove(&mut self, table: &str, key: &[u8]) {
        self.own.delete(table, key);
    }

    pub(crate) fn add_counter(&mut self, name: &str, delta: i64) {
        self.own.add_counter(name, delta);
    }

    pub(crate) fn read_counter(&self, name: &str) -> Result<u64> {
        let base = base_get(self.base, COUNTERS_TABLE, name.as_bytes())?.and_then(|bytes| decode_u64(&bytes)).unwrap_or(0);
        let total = i128::from(base) + i128::from(self.batch.counter(name)) + i128::from(self.own.counter(name));
        Ok(u64::try_from(total.max(0)).unwrap_or(0))
    }

    fn overlay_entries(
        &self,
        table: &str,
        lower: &Bound<Vec<u8>>,
        upper: &Bound<Vec<u8>>,
        reverse: bool,
    ) -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
        let mut merged: BTreeMap<Vec<u8>, Option<Vec<u8>>> = BTreeMap::new();
        for (key, value) in self.batch.range(table, lower, upper, false) {
            merged.insert(key, value);
        }
        for (key, value) in self.own.range(table, lower, upper, false) {
            merged.insert(key, value);
        }
        let mut entries: Vec<_> = merged.into_iter().filter(|(key, _)| in_bounds(key, lower, upper)).collect();
        if reverse {
            entries.reverse();
        }
        entries
    }
}

fn in_bounds(key: &[u8], lower: &Bound<Vec<u8>>, upper: &Bound<Vec<u8>>) -> bool {
    let above = match lower {
        Bound::Included(value) => key >= value.as_slice(),
        Bound::Excluded(value) => key > value.as_slice(),
        Bound::Unbounded => true,
    };
    let below = match upper {
        Bound::Included(value) => key <= value.as_slice(),
        Bound::Excluded(value) => key < value.as_slice(),
        Bound::Unbounded => true,
    };
    above && below
}

impl sealed::Sealed for WriteTx<'_> {}
impl Reader for WriteTx<'_> {}

impl raw::ReaderExt for WriteTx<'_> {
    fn lookup_bytes(&self, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if let Some(value) = self.own.get(table, key) {
            return Ok(value.cloned());
        }
        if let Some(value) = self.batch.get(table, key) {
            return Ok(value.cloned());
        }
        if self.batch.dropped.contains(table) {
            return Ok(None);
        }
        base_get(self.base, table, key)
    }

    fn scan_bytes(&self, table: &str, lower: Bound<Vec<u8>>, upper: Bound<Vec<u8>>, reverse: bool) -> Result<Scan<'_>> {
        let overlay = self.overlay_entries(table, &lower, &upper, reverse);
        if self.batch.dropped.contains(table) {
            return Ok(Scan::new(Box::new(std::iter::empty()), overlay, reverse));
        }
        let base = base_scan(self.base, table, lower, upper, reverse)?;
        Ok(Scan::new(base, overlay, reverse))
    }

    fn counter(&self, name: &str) -> Result<u64> {
        self.read_counter(name)
    }
}

pub(crate) fn writer_loop(
    database: Arc<Database>,
    receiver: std::sync::mpsc::Receiver<Submission>,
    schema: &'static SchemaDescriptor,
    gate: Arc<Gate>,
    counters: Arc<RuntimeCounters>,
    max_batch_size: usize,
    batch_delay_ms: u64,
) {
    loop {
        let first = match receiver.recv() {
            Ok(submission) => submission,
            Err(_) => break,
        };
        let mut batch = vec![first];
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(batch_delay_ms);
        while batch.len() < max_batch_size {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match receiver.recv_timeout(remaining) {
                Ok(submission) => batch.push(submission),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        counters.observe_batch(batch.len());
        process_batch(&database, batch, schema, &gate, &counters);
    }
}

fn process_batch(
    database: &Arc<Database>,
    batch: Vec<Submission>,
    schema: &'static SchemaDescriptor,
    gate: &Arc<Gate>,
    counters: &Arc<RuntimeCounters>,
) {
    let started = std::time::Instant::now();
    if let Some(wait_ms) = batch.iter().map(|submission| started.duration_since(submission.enqueued).as_millis() as u64).max() {
        counters.observe_wait(wait_ms);
    }
    let read = match database.begin_read() {
        Ok(read) => read,
        Err(error) => {
            let error = Error::from(StorageError::from(error));
            for submission in batch {
                submission.deliver.fail_commit(&error);
            }
            return;
        }
    };
    let applied = read_meta_u64(&read, APPLIED_VERSION_KEY).unwrap_or(None).unwrap_or(0);
    if applied != gate.applied() {
        let error = Error::SchemaDrift { reason: "the store schema changed under an open writer".to_owned() };
        for submission in batch {
            submission.deliver.fail_commit(&error);
        }
        return;
    }
    let mut overlay = Overlay::default();
    let mut successes: Vec<Arc<dyn Deliver>> = Vec::new();
    let mut rows_written = 0u64;
    let mut rows_deleted = 0u64;
    for submission in batch {
        let mut tx = WriteTx::new(&read, &overlay, schema);
        let succeeded = (submission.run)(&mut tx);
        if succeeded {
            let own = tx.into_overlay();
            rows_written += own.tables.values().map(|entries| entries.values().filter(|value| value.is_some()).count() as u64).sum::<u64>();
            rows_deleted += own.tables.values().map(|entries| entries.values().filter(|value| value.is_none()).count() as u64).sum::<u64>();
            overlay.absorb(own);
            successes.push(submission.deliver);
        } else {
            submission.deliver.finish();
        }
    }
    if successes.is_empty() {
        return;
    }
    let write = match database.begin_write() {
        Ok(write) => write,
        Err(error) => {
            let error = Error::from(StorageError::from(error));
            for deliver in successes {
                deliver.fail_commit(&error);
            }
            return;
        }
    };
    let mut write = write;
    if write.set_durability(Durability::Immediate).is_err() {
        let error = Error::Storage(StorageError::Corruption { reason: "could not select immediate durability".to_owned() });
        for deliver in successes {
            deliver.fail_commit(&error);
        }
        return;
    }
    write.set_two_phase_commit(true);
    if let Err(error) = apply_overlay(&write, &overlay) {
        for deliver in successes {
            deliver.fail_commit(&error);
        }
        return;
    }
    match write.commit() {
        Ok(()) => {
            counters.commits.fetch_add(1, Ordering::Relaxed);
            counters.rows_written.fetch_add(rows_written, Ordering::Relaxed);
            counters.rows_deleted.fetch_add(rows_deleted, Ordering::Relaxed);
            if let Some(applied) =
                overlay.get(META_TABLE, APPLIED_VERSION_KEY.as_bytes()).and_then(|value| value.and_then(|bytes| decode_u64(bytes)))
            {
                let stored = overlay
                    .get(META_TABLE, crate::internal::FINGERPRINT_KEY.as_bytes())
                    .and_then(|value| value.and_then(|bytes| decode_u64(bytes)))
                    .unwrap_or(0);
                let matches_schema = stored == fingerprint(schema) && applied == schema.latest_migration;
                gate.set(applied, matches_schema, if matches_schema { None } else { Some("the store requires migrations".to_owned()) });
            }
            for deliver in successes {
                deliver.finish();
            }
        }
        Err(error) => {
            let error = Error::from(StorageError::from(error));
            for deliver in successes {
                deliver.fail_commit(&error);
            }
        }
    }
}

fn apply_overlay(write: &WriteTransaction, overlay: &Overlay) -> Result<()> {
    for operation in &overlay.ddl {
        match operation {
            DdlOp::DropTable(name) => {
                write.delete_table(bytes_table(name)).map_err(StorageError::from)?;
            }
        }
    }
    for (table, entries) in &overlay.tables {
        if entries.is_empty() {
            continue;
        }
        let mut handle = write.open_table(bytes_table(table)).map_err(StorageError::from)?;
        for (key, value) in entries {
            match value {
                Some(bytes) => {
                    handle.insert(key.as_slice(), bytes.as_slice()).map_err(StorageError::from)?;
                }
                None => {
                    handle.remove(key.as_slice()).map_err(StorageError::from)?;
                }
            }
        }
    }
    if !overlay.counters.is_empty() {
        let mut handle = write.open_table(bytes_table(COUNTERS_TABLE)).map_err(StorageError::from)?;
        for (name, delta) in &overlay.counters {
            let current = handle.get(name.as_bytes()).map_err(StorageError::from)?.and_then(|guard| decode_u64(guard.value())).unwrap_or(0);
            let total = i128::from(current) + i128::from(*delta);
            let next = u64::try_from(total.max(0)).unwrap_or(0);
            handle.insert(name.as_bytes(), encode_u64(next).as_slice()).map_err(StorageError::from)?;
        }
    }
    Ok(())
}

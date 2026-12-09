use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use apsa_codec::{
    Encode,
    wire::{Reader, Writer},
};
use apsa_core::Shutdown;
use async_executor::Executor;
use event_listener::Event;

use crate::descriptor::{JobDescriptor, QueueDescriptor};
use crate::error::{Error, Result};
use crate::internal::{JOB_SEQUENCE_KEY, META_TABLE, decode_u64, dedup_table, encode_u64, failed_table, jobs_table, queue_counter};
use crate::store::raw::ReaderExt;
use crate::store::{Reader as ReaderTrait, Store, WriteTx};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Priority {
    High = 0,
    #[default]
    Normal = 1,
    Low = 2,
}

impl Priority {
    fn from_byte(byte: u8) -> Self {
        match byte {
            0 => Self::High,
            2 => Self::Low,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnExisting {
    Keep,
    Promote,
    Replace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushOutcome {
    Inserted,
    Promoted,
    Replaced,
    Kept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PushOptions {
    pub priority: Priority,
    pub delay_ms: Option<u64>,
    pub on_existing: OnExisting,
}

impl Default for PushOptions {
    fn default() -> Self {
        Self { priority: Priority::Normal, delay_ms: None, on_existing: OnExisting::Keep }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(u64);

impl JobId {
    #[must_use]
    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Clone)]
pub struct JobCx {
    job_id: JobId,
    attempt: u32,
    max_retries: u32,
    shutdown: Shutdown,
}

impl JobCx {
    #[must_use]
    pub fn job_id(&self) -> JobId {
        self.job_id
    }

    #[must_use]
    pub fn attempt(&self) -> u32 {
        self.attempt
    }

    #[must_use]
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    #[must_use]
    pub fn is_shutting_down(&self) -> bool {
        self.shutdown.is_triggered()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error("retryable error: {reason}")]
    Retry { reason: String },
    #[error("retry after {delay_ms}ms: {reason}")]
    RetryAfter { delay_ms: u64, reason: String },
    #[error("fatal error: {reason}")]
    Fatal { reason: String },
}

pub type JobResult = std::result::Result<(), JobError>;
pub type QueuePayload = Vec<u8>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueHealth {
    pub pending: u64,
    pub scheduled: u64,
    pub running: u64,
    pub failed: u64,
    pub oldest_ready_age_ms: Option<u64>,
}

pub trait Job: Encode + for<'de> apsa_codec::Decode<'de> + Send + Sync + 'static {
    const DESCRIPTOR: JobDescriptor;

    fn dedup_key(&self) -> Option<Vec<u8>>;
}

pub trait QueueWorker: Send + Sync + 'static {
    fn dispatch(&self, cx: JobCx, ordinal: u16, payload: QueuePayload) -> Pin<Box<dyn Future<Output = JobResult> + Send + '_>>;
}

pub trait Worker: Send + 'static {
    fn run(self, store: Store, executor: Arc<Executor<'static>>, shutdown: Shutdown) -> Pin<Box<dyn Future<Output = ()> + Send>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobState {
    Pending,
    Running,
}

#[derive(Clone, Debug)]
struct JobRecord {
    id: u64,
    ordinal: u16,
    priority: Priority,
    run_at_ms: u64,
    attempts: u32,
    state: JobState,
    lease_deadline_ms: u64,
    payload: Vec<u8>,
    last_error: String,
    dedup: Option<Vec<u8>>,
}

impl JobRecord {
    fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.varint(self.id);
        writer.varint(u64::from(self.ordinal));
        writer.byte(self.priority as u8);
        writer.byte(u8::from(self.state == JobState::Running));
        writer.varint(u64::from(self.attempts));
        writer.varint(self.run_at_ms);
        writer.varint(self.lease_deadline_ms);
        writer.varint(self.payload.len() as u64);
        writer.bytes(&self.payload);
        writer.varint(self.last_error.len() as u64);
        writer.bytes(self.last_error.as_bytes());
        writer.byte(u8::from(self.dedup.is_some()));
        if let Some(dedup) = &self.dedup {
            writer.varint(dedup.len() as u64);
            writer.bytes(dedup);
        }
        writer.into_vec()
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(bytes);
        let id = reader.varint().map_err(corrupt)?;
        let ordinal = u16::try_from(reader.varint().map_err(corrupt)?).map_err(|_| corrupt("ordinal overflow"))?;
        let priority = Priority::from_byte(reader.byte().map_err(corrupt)?);
        let state = if reader.byte().map_err(corrupt)? == 0 { JobState::Pending } else { JobState::Running };
        let attempts = u32::try_from(reader.varint().map_err(corrupt)?).map_err(|_| corrupt("attempt overflow"))?;
        let run_at_ms = reader.varint().map_err(corrupt)?;
        let lease_deadline_ms = reader.varint().map_err(corrupt)?;
        let payload_len = usize::try_from(reader.varint().map_err(corrupt)?).map_err(|_| corrupt("payload length overflow"))?;
        let payload = reader.take(payload_len).map_err(corrupt)?.to_vec();
        let error_len = usize::try_from(reader.varint().map_err(corrupt)?).map_err(|_| corrupt("error length overflow"))?;
        let last_error = String::from_utf8_lossy(reader.take(error_len).map_err(corrupt)?).into_owned();
        let dedup = if reader.byte().map_err(corrupt)? == 0 {
            None
        } else {
            let len = usize::try_from(reader.varint().map_err(corrupt)?).map_err(|_| corrupt("dedup length overflow"))?;
            Some(reader.take(len).map_err(corrupt)?.to_vec())
        };
        Ok(Self { id, ordinal, priority, run_at_ms, attempts, state, lease_deadline_ms, payload, last_error, dedup })
    }

    fn key(&self) -> Vec<u8> {
        job_key(self.priority, self.run_at_ms, self.id)
    }
}

fn corrupt(reason: impl std::fmt::Display) -> Error {
    Error::Storage(crate::error::StorageError::Corruption { reason: format!("job record is invalid: {reason}") })
}

fn job_key(priority: Priority, run_at_ms: u64, id: u64) -> Vec<u8> {
    let mut key = Vec::with_capacity(17);
    key.push(priority as u8);
    key.extend_from_slice(&run_at_ms.to_be_bytes());
    key.extend_from_slice(&id.to_be_bytes());
    key
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_millis() as u64).unwrap_or(0)
}

pub fn push<J: Job>(tx: &mut WriteTx<'_>, job: J) -> Result<PushOutcome> {
    let options = PushOptions { priority: J::DESCRIPTOR.priority, ..PushOptions::default() };
    push_with(tx, job, options)
}

pub fn push_with<J: Job>(tx: &mut WriteTx<'_>, job: J, options: PushOptions) -> Result<PushOutcome> {
    let descriptor = J::DESCRIPTOR;
    let queue = descriptor.queue;
    let payload = apsa_codec::to_vec(&job);
    let dedup = if descriptor.dedup_field.is_some() { job.dedup_key() } else { None };
    let run_at_ms = now_ms().saturating_add(options.delay_ms.unwrap_or(0));
    let sequence = read_sequence(tx)?.saturating_add(1);
    write_sequence(tx, sequence);
    let jobs = jobs_table(queue);
    let dedup_table_name = dedup_table(queue);
    if let Some(dedup_key) = &dedup
        && let Some(existing) = tx.lookup_bytes(&dedup_table_name, dedup_key)?
    {
        let existing_id = decode_u64(&existing).unwrap_or(0);
        if let Some((key, mut record)) = find_record(tx, queue, existing_id)? {
            match options.on_existing {
                OnExisting::Keep => return Ok(PushOutcome::Kept),
                OnExisting::Replace => {
                    record.priority = options.priority;
                    record.run_at_ms = run_at_ms;
                    record.state = JobState::Pending;
                    record.attempts = 0;
                    record.lease_deadline_ms = 0;
                    record.payload = payload;
                    record.last_error.clear();
                    tx.remove(&jobs, &key);
                    tx.put(&jobs, record.key(), record.encode());
                    return Ok(PushOutcome::Replaced);
                }
                OnExisting::Promote => {
                    record.priority = options.priority.min(record.priority);
                    record.run_at_ms = record.run_at_ms.min(run_at_ms);
                    tx.remove(&jobs, &key);
                    tx.put(&jobs, record.key(), record.encode());
                    return Ok(PushOutcome::Promoted);
                }
            }
        }
        write_sequence_target(tx, &dedup_table_name, dedup_key, sequence);
    }
    let record = JobRecord {
        id: sequence,
        ordinal: descriptor.ordinal,
        priority: options.priority,
        run_at_ms,
        attempts: 0,
        state: JobState::Pending,
        lease_deadline_ms: 0,
        payload,
        last_error: String::new(),
        dedup: dedup.clone(),
    };
    tx.put(&jobs, record.key(), record.encode());
    if let Some(dedup_key) = &dedup {
        tx.put(&dedup_table_name, dedup_key.clone(), encode_u64(sequence));
    }
    tx.add_counter(&queue_counter(queue, "pending"), 1);
    Ok(PushOutcome::Inserted)
}

fn write_sequence_target(tx: &mut WriteTx<'_>, table: &str, key: &[u8], value: u64) {
    tx.put(table, key.to_vec(), encode_u64(value));
}

fn read_sequence(tx: &WriteTx<'_>) -> Result<u64> {
    Ok(tx.lookup_bytes(META_TABLE, JOB_SEQUENCE_KEY.as_bytes())?.and_then(|bytes| decode_u64(&bytes)).unwrap_or(0))
}

fn write_sequence(tx: &mut WriteTx<'_>, value: u64) {
    tx.put(META_TABLE, JOB_SEQUENCE_KEY.as_bytes().to_vec(), encode_u64(value));
}

fn find_record(tx: &WriteTx<'_>, queue: &str, id: u64) -> Result<Option<(Vec<u8>, JobRecord)>> {
    let name = jobs_table(queue);
    let scan = tx.scan_bytes(&name, std::ops::Bound::Unbounded, std::ops::Bound::Unbounded, false)?;
    for item in scan {
        let (key, value) = item?;
        let record = JobRecord::decode(&value)?;
        if record.id == id {
            return Ok(Some((key, record)));
        }
    }
    Ok(None)
}

pub fn queue_health(reader: &impl ReaderTrait, queue: &str) -> Result<QueueHealth> {
    let now = now_ms();
    let name = jobs_table(queue);
    let mut health = QueueHealth::default();
    let mut oldest = None;
    let scan = reader.scan_bytes(&name, std::ops::Bound::Unbounded, std::ops::Bound::Unbounded, false)?;
    for item in scan {
        let (_key, value) = item?;
        let record = JobRecord::decode(&value)?;
        match record.state {
            JobState::Running => health.running += 1,
            JobState::Pending if record.run_at_ms <= now => {
                health.pending += 1;
                oldest = Some(oldest.map_or(record.run_at_ms, |current: u64| current.min(record.run_at_ms)));
            }
            JobState::Pending => health.scheduled += 1,
        }
    }
    health.failed = reader.counter(&queue_counter(queue, "failed"))?;
    health.oldest_ready_age_ms = oldest.map(|at| now.saturating_sub(at));
    Ok(health)
}

pub fn purge_failed(tx: &mut WriteTx<'_>, queue: &str) -> Result<u64> {
    let name = failed_table(queue);
    let mut keys = Vec::new();
    let scan = tx.scan_bytes(&name, std::ops::Bound::Unbounded, std::ops::Bound::Unbounded, false)?;
    for item in scan {
        let (key, _value) = item?;
        keys.push(key);
    }
    let count = keys.len() as u64;
    for key in keys {
        tx.remove(&name, &key);
    }
    tx.add_counter(&queue_counter(queue, "failed"), -(count as i64));
    Ok(count)
}

pub struct QueueRunner<W> {
    worker: W,
    queue: &'static QueueDescriptor,
    max_concurrent: usize,
    poll_interval_ms: u64,
}

impl<W: QueueWorker> QueueRunner<W> {
    #[must_use]
    pub fn new(queue: &'static QueueDescriptor, worker: W) -> Self {
        Self { worker, queue, max_concurrent: 1, poll_interval_ms: 50 }
    }

    #[must_use]
    pub fn concurrency(mut self, max_concurrent: usize) -> Self {
        self.max_concurrent = max_concurrent.max(1);
        self
    }

    #[must_use]
    pub fn poll_interval_ms(mut self, interval_ms: u64) -> Self {
        self.poll_interval_ms = interval_ms.max(1);
        self
    }
}

impl<W: QueueWorker> Worker for QueueRunner<W> {
    fn run(self, store: Store, executor: Arc<Executor<'static>>, shutdown: Shutdown) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(runner_loop(self, store, executor, shutdown))
    }
}

struct Active {
    count: AtomicUsize,
    event: Event,
}

impl Active {
    fn new() -> Self {
        Self { count: AtomicUsize::new(0), event: Event::new() }
    }

    fn increment(&self) {
        self.count.fetch_add(1, Ordering::SeqCst);
    }

    fn decrement(&self) {
        if self.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.event.notify(usize::MAX);
        }
    }

    fn is_idle(&self) -> bool {
        self.count.load(Ordering::SeqCst) == 0
    }
}

async fn runner_loop<W: QueueWorker>(runner: QueueRunner<W>, store: Store, executor: Arc<Executor<'static>>, shutdown: Shutdown) {
    let worker = Arc::new(runner.worker);
    let queue = runner.queue;
    let max_concurrent = runner.max_concurrent;
    let poll_interval_ms = runner.poll_interval_ms;
    let active = Arc::new(Active::new());
    loop {
        let shutting_down = shutdown.is_triggered();
        if !shutting_down {
            let free = max_concurrent.saturating_sub(active.count.load(Ordering::SeqCst));
            let now = now_ms();
            let _ = store.write(move |tx| reap(tx, queue, now)).await;
            if free > 0 {
                let claimed = store.write(move |tx| claim(tx, queue, free, now)).await.unwrap_or_default();
                for job in claimed {
                    active.increment();
                    let worker = Arc::clone(&worker);
                    let store = store.clone();
                    let shutdown = shutdown.clone();
                    let active = Arc::clone(&active);
                    executor
                        .spawn(async move {
                            run_job(worker.as_ref(), &store, queue, job, &shutdown).await;
                            active.decrement();
                        })
                        .detach();
                }
            }
        }
        if shutting_down && active.is_idle() {
            return;
        }
        let timer = async_io::Timer::after(std::time::Duration::from_millis(poll_interval_ms));
        if shutting_down {
            timer.await;
        } else {
            futures_lite::future::or(
                async {
                    shutdown.wait().await;
                },
                async {
                    timer.await;
                },
            )
            .await;
        }
    }
}

struct ClaimedJob {
    key: Vec<u8>,
    record: JobRecord,
}

fn claim(tx: &mut WriteTx<'_>, queue: &'static QueueDescriptor, max: usize, now: u64) -> Result<Vec<ClaimedJob>> {
    let name = jobs_table(queue.name);
    let mut candidates = Vec::new();
    let scan = tx.scan_bytes(&name, std::ops::Bound::Unbounded, std::ops::Bound::Unbounded, false)?;
    for item in scan {
        let (key, value) = item?;
        let record = JobRecord::decode(&value)?;
        if record.state == JobState::Pending && record.run_at_ms <= now {
            candidates.push((key, record));
            if candidates.len() >= max {
                break;
            }
        }
    }
    let mut claimed = Vec::new();
    for (key, mut record) in candidates {
        let descriptor = queue.job(record.ordinal);
        let lease_ms = descriptor.map_or(60_000, |job| job.lease_ms);
        record.state = JobState::Running;
        record.attempts = record.attempts.saturating_add(1);
        record.lease_deadline_ms = now.saturating_add(lease_ms);
        tx.remove(&name, &key);
        tx.put(&name, record.key(), record.encode());
        remove_dedup_if_owned(tx, queue.name, &record)?;
        tx.add_counter(&queue_counter(queue.name, "pending"), -1);
        tx.add_counter(&queue_counter(queue.name, "running"), 1);
        claimed.push(ClaimedJob { key: record.key(), record });
    }
    Ok(claimed)
}

fn remove_dedup_if_owned(tx: &mut WriteTx<'_>, queue: &str, record: &JobRecord) -> Result<()> {
    let Some(dedup) = &record.dedup else {
        return Ok(());
    };
    let name = dedup_table(queue);
    if let Some(bytes) = tx.lookup_bytes(&name, dedup)?
        && decode_u64(&bytes) == Some(record.id)
    {
        tx.remove(&name, dedup);
    }
    Ok(())
}

fn reap(tx: &mut WriteTx<'_>, queue: &'static QueueDescriptor, now: u64) -> Result<u64> {
    let name = jobs_table(queue.name);
    let mut expired = Vec::new();
    let scan = tx.scan_bytes(&name, std::ops::Bound::Unbounded, std::ops::Bound::Unbounded, false)?;
    for item in scan {
        let (key, value) = item?;
        let record = JobRecord::decode(&value)?;
        if record.state == JobState::Running && record.lease_deadline_ms <= now {
            expired.push((key, record));
        }
    }
    let count = expired.len() as u64;
    for (key, record) in expired {
        let exhausted = queue.job(record.ordinal).is_none_or(|descriptor| record.attempts > descriptor.max_retries);
        if exhausted {
            fail(tx, queue, &key, &record, "lease expired")?;
        } else {
            let delay = queue.job(record.ordinal).map_or(0, |descriptor| backoff_ms(descriptor, record.attempts));
            requeue(tx, queue, &key, record, delay, "lease expired")?;
        }
    }
    Ok(count)
}

async fn run_job<W: QueueWorker>(worker: &W, store: &Store, queue: &'static QueueDescriptor, job: ClaimedJob, shutdown: &Shutdown) {
    let Some(descriptor) = queue.job(job.record.ordinal) else {
        let reason = format!("job ordinal {} is not declared by this schema", job.record.ordinal);
        let _ = store.write(move |tx| fail(tx, queue, &job.key, &job.record, &reason)).await;
        return;
    };
    let cx = JobCx {
        job_id: JobId(job.record.id),
        attempt: job.record.attempts,
        max_retries: descriptor.max_retries,
        shutdown: shutdown.clone(),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let heartbeat = heartbeat_loop(store.clone(), queue, job.key.clone(), job.record.id, descriptor.lease_ms, Arc::clone(&cancel));
    let payload = job.record.payload.clone();
    let dispatch = worker.dispatch(cx, job.record.ordinal, payload);
    let result = futures_lite::future::or(dispatch, async move {
        heartbeat.await;
        std::future::pending::<JobResult>().await
    })
    .await;
    cancel.store(true, Ordering::SeqCst);
    let key = job.key.clone();
    let record = job.record.clone();
    match result {
        Ok(()) => {
            let _ = store.write(move |tx| succeed(tx, queue, &key, &record)).await;
        }
        Err(JobError::Fatal { reason }) => {
            let _ = store.write(move |tx| fail(tx, queue, &key, &record, &reason)).await;
        }
        Err(JobError::Retry { reason }) => {
            let exhausted = record.attempts > descriptor.max_retries;
            let delay = backoff_ms(descriptor, record.attempts);
            let _ =
                store
                    .write(move |tx| {
                        if exhausted { fail(tx, queue, &key, &record, &reason) } else { requeue(tx, queue, &key, record, delay, &reason) }
                    })
                    .await;
        }
        Err(JobError::RetryAfter { delay_ms, reason }) => {
            let exhausted = record.attempts > descriptor.max_retries;
            let _ = store
                .write(move |tx| {
                    if exhausted { fail(tx, queue, &key, &record, &reason) } else { requeue(tx, queue, &key, record, delay_ms, &reason) }
                })
                .await;
        }
    }
}

async fn heartbeat_loop(store: Store, queue: &'static QueueDescriptor, key: Vec<u8>, id: u64, lease_ms: u64, cancel: Arc<AtomicBool>) {
    let interval = (lease_ms / 3).max(1);
    while !cancel.load(Ordering::SeqCst) {
        async_io::Timer::after(std::time::Duration::from_millis(interval)).await;
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let key = key.clone();
        let renewed = store.write(move |tx| renew(tx, queue, &key, id, lease_ms)).await.unwrap_or(false);
        if !renewed {
            break;
        }
    }
}

fn backoff_ms(descriptor: &JobDescriptor, attempt: u32) -> u64 {
    let factor = 1u64.checked_shl(attempt.saturating_sub(1)).unwrap_or(u64::MAX);
    descriptor.backoff_ms.saturating_mul(factor).min(descriptor.max_backoff_ms)
}

fn renew(tx: &mut WriteTx<'_>, queue: &'static QueueDescriptor, key: &[u8], id: u64, lease_ms: u64) -> Result<bool> {
    let name = jobs_table(queue.name);
    let Some(bytes) = tx.lookup_bytes(&name, key)? else {
        return Ok(false);
    };
    let mut record = JobRecord::decode(&bytes)?;
    if record.id != id || record.state != JobState::Running {
        return Ok(false);
    }
    record.lease_deadline_ms = now_ms().saturating_add(lease_ms);
    tx.put(&name, key.to_vec(), record.encode());
    Ok(true)
}

fn succeed(tx: &mut WriteTx<'_>, queue: &'static QueueDescriptor, key: &[u8], record: &JobRecord) -> Result<()> {
    let name = jobs_table(queue.name);
    tx.remove(&name, key);
    remove_dedup_if_owned(tx, queue.name, record)?;
    tx.add_counter(&queue_counter(queue.name, "running"), -1);
    Ok(())
}

fn fail(tx: &mut WriteTx<'_>, queue: &'static QueueDescriptor, key: &[u8], record: &JobRecord, reason: &str) -> Result<()> {
    let name = jobs_table(queue.name);
    if superseded(tx, queue, record)? {
        tx.remove(&name, key);
        tx.add_counter(&queue_counter(queue.name, "running"), -1);
        return Ok(());
    }
    let finished_at_ms = now_ms();
    let failed = failed_table(queue.name);
    let mut value = Vec::new();
    value.extend_from_slice(&encode_u64(record.id));
    value.extend_from_slice(&encode_u64(u64::from(record.ordinal)));
    value.extend_from_slice(&encode_u64(u64::from(record.attempts)));
    value.extend_from_slice(&encode_u64(finished_at_ms));
    value.extend_from_slice(&encode_u64(record.payload.len() as u64));
    value.extend_from_slice(&record.payload);
    value.extend_from_slice(reason.as_bytes());
    let mut failed_key = finished_at_ms.to_be_bytes().to_vec();
    failed_key.extend_from_slice(&record.id.to_be_bytes());
    tx.put(&failed, failed_key, value);
    tx.remove(&name, key);
    remove_dedup_if_owned(tx, queue.name, record)?;
    tx.add_counter(&queue_counter(queue.name, "running"), -1);
    tx.add_counter(&queue_counter(queue.name, "failed"), 1);
    Ok(())
}

fn requeue(
    tx: &mut WriteTx<'_>,
    queue: &'static QueueDescriptor,
    key: &[u8],
    mut record: JobRecord,
    delay_ms: u64,
    reason: &str,
) -> Result<()> {
    let name = jobs_table(queue.name);
    if superseded(tx, queue, &record)? {
        tx.remove(&name, key);
        tx.add_counter(&queue_counter(queue.name, "running"), -1);
        return Ok(());
    }
    restore_dedup(tx, queue.name, &record)?;
    record.state = JobState::Pending;
    record.run_at_ms = now_ms().saturating_add(delay_ms);
    record.lease_deadline_ms = 0;
    record.last_error = reason.to_owned();
    tx.remove(&name, key);
    tx.put(&name, record.key(), record.encode());
    tx.add_counter(&queue_counter(queue.name, "running"), -1);
    tx.add_counter(&queue_counter(queue.name, "pending"), 1);
    Ok(())
}

fn restore_dedup(tx: &mut WriteTx<'_>, queue: &str, record: &JobRecord) -> Result<()> {
    let Some(dedup) = &record.dedup else {
        return Ok(());
    };
    let name = dedup_table(queue);
    match tx.lookup_bytes(&name, dedup)? {
        Some(bytes) if decode_u64(&bytes) == Some(record.id) => Ok(()),
        Some(_) => Ok(()),
        None => {
            tx.put(&name, dedup.clone(), encode_u64(record.id));
            Ok(())
        }
    }
}

fn superseded(tx: &mut WriteTx<'_>, queue: &QueueDescriptor, record: &JobRecord) -> Result<bool> {
    let Some(dedup) = &record.dedup else {
        return Ok(false);
    };
    let name = dedup_table(queue.name);
    match tx.lookup_bytes(&name, dedup)? {
        Some(bytes) => Ok(decode_u64(&bytes).is_some_and(|owner| owner != record.id)),
        None => Ok(false),
    }
}

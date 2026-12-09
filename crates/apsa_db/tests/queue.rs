mod support;

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use apsa_db::{
    JobCx, JobError, JobResult, OnExisting, Priority, PushOptions, PushOutcome, QueuePayload, QueueRunner, QueueWorker, Shutdown, Store,
    Worker, purge_failed, push, push_with, queue_health,
};
use async_executor::Executor;
use futures_lite::future::block_on;
use support::*;
use uuid::Uuid;

fn run_runner<W: QueueWorker>(store: &Store, shutdown: &Shutdown, worker: W, concurrency: usize, duration_ms: u64) {
    let executor = Arc::new(Executor::new());
    let runner = QueueRunner::new(&JOBS, worker).concurrency(concurrency).poll_interval_ms(2);
    let future = runner.run(store.clone(), Arc::clone(&executor), shutdown.clone());
    let trigger = async {
        async_io::Timer::after(Duration::from_millis(duration_ms)).await;
        shutdown.trigger();
    };
    block_on(futures_lite::future::zip(executor.run(future), trigger));
}

struct CollectWorker {
    seen: Arc<Mutex<Vec<u32>>>,
    slow_ms: u64,
}

impl QueueWorker for CollectWorker {
    fn dispatch(
        &self,
        _cx: JobCx,
        ordinal: u16,
        payload: QueuePayload,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = JobResult> + Send + '_>> {
        let seen = Arc::clone(&self.seen);
        let slow_ms = self.slow_ms;
        Box::pin(async move {
            match ordinal {
                2 => {
                    let job: Work = apsa_codec::from_slice(&payload).map_err(|error| JobError::Fatal { reason: error.to_string() })?;
                    seen.lock().map_err(|_| JobError::Fatal { reason: "lock".to_owned() })?.push(job.value);
                }
                1 => {
                    let job: Ping = apsa_codec::from_slice(&payload).map_err(|error| JobError::Fatal { reason: error.to_string() })?;
                    seen.lock().map_err(|_| JobError::Fatal { reason: "lock".to_owned() })?.push(u32::from(job.note.len() as u16));
                }
                _ => return Err(JobError::Fatal { reason: "unknown".to_owned() }),
            }
            if slow_ms > 0 {
                async_io::Timer::after(Duration::from_millis(slow_ms)).await;
            }
            Ok(())
        })
    }
}

fn seen() -> Arc<Mutex<Vec<u32>>> {
    Arc::new(Mutex::new(Vec::new()))
}

#[test]
fn push_outcomes_cover_every_policy() {
    let directory = TempDir::new("push");
    let store = open_migrated(&directory.store());
    let user = Uuid::from_u128(1);
    let outcomes = block_on(store.write(move |tx| {
        let keep = push(tx, Ping { user_id: user, note: "first".to_owned() })?;
        let kept = push(tx, Ping { user_id: user, note: "ignored".to_owned() })?;
        let promoted = push_with(
            tx,
            Ping { user_id: user, note: "ignored".to_owned() },
            PushOptions { priority: Priority::High, delay_ms: None, on_existing: OnExisting::Promote },
        )?;
        let replaced = push_with(
            tx,
            Ping { user_id: user, note: "replacement".to_owned() },
            PushOptions { priority: Priority::Low, delay_ms: None, on_existing: OnExisting::Replace },
        )?;
        let independent = push(tx, Work { value: 7 })?;
        let work = push(tx, Work { value: 8 })?;
        Ok((keep, kept, promoted, replaced, independent, work))
    }))
    .expect("push");
    assert_eq!(
        outcomes,
        (
            PushOutcome::Inserted,
            PushOutcome::Kept,
            PushOutcome::Promoted,
            PushOutcome::Replaced,
            PushOutcome::Inserted,
            PushOutcome::Inserted
        )
    );
    let health = queue_health(&store, "jobs").expect("health");
    assert_eq!(health.pending, 3);
    assert_eq!(health.scheduled, 0);
}

#[test]
fn delay_marks_jobs_as_scheduled() {
    let directory = TempDir::new("delay");
    let store = open_migrated(&directory.store());
    block_on(store.write(move |tx| {
        push_with(tx, Work { value: 1 }, PushOptions { priority: Priority::Normal, delay_ms: Some(60_000), on_existing: OnExisting::Keep })
    }))
    .expect("push");
    let health = queue_health(&store, "jobs").expect("health");
    assert_eq!(health.pending, 0);
    assert_eq!(health.scheduled, 1);
}

#[test]
fn runner_processes_and_removes_jobs() {
    let directory = TempDir::new("process");
    let store = open_migrated(&directory.store());
    block_on(store.write(move |tx| {
        push(tx, Work { value: 1 })?;
        push(tx, Work { value: 2 })
    }))
    .expect("push");
    let shutdown = Shutdown::new();
    let seen = seen();
    run_runner(&store, &shutdown, CollectWorker { seen: Arc::clone(&seen), slow_ms: 0 }, 2, 120);
    let health = queue_health(&store, "jobs").expect("health");
    assert_eq!(health.pending, 0);
    assert_eq!(health.running, 0);
    assert_eq!(health.failed, 0);
    let processed = seen.lock().expect("lock").clone();
    assert_eq!(processed.len(), 2);
}

#[test]
fn priority_orders_claims() {
    let directory = TempDir::new("priority");
    let store = open_migrated(&directory.store());
    block_on(store.write(move |tx| {
        push_with(tx, Work { value: 1 }, PushOptions { priority: Priority::Low, delay_ms: None, on_existing: OnExisting::Keep })?;
        push_with(tx, Work { value: 2 }, PushOptions { priority: Priority::High, delay_ms: None, on_existing: OnExisting::Keep })
    }))
    .expect("push");
    let shutdown = Shutdown::new();
    let seen = seen();
    run_runner(&store, &shutdown, CollectWorker { seen: Arc::clone(&seen), slow_ms: 0 }, 1, 100);
    assert_eq!(seen.lock().expect("lock").as_slice(), &[2, 1]);
}

#[test]
fn retries_then_fails_and_purges() {
    let directory = TempDir::new("retry");
    let store = open_migrated(&directory.store());
    let user = Uuid::from_u128(1);
    block_on(store.write(move |tx| push(tx, Ping { user_id: user, note: "retry".to_owned() }))).expect("push");
    let shutdown = Shutdown::new();
    run_runner(&store, &shutdown, RetryWorker, 1, 250);
    let health = queue_health(&store, "jobs").expect("health");
    assert_eq!(health.pending, 0);
    assert_eq!(health.running, 0);
    assert_eq!(health.failed, 1);
    let purged = block_on(store.write(|tx| purge_failed(tx, "jobs"))).expect("purge");
    assert_eq!(purged, 1);
    assert_eq!(queue_health(&store, "jobs").expect("health").failed, 0);
}

#[test]
fn fatal_jobs_are_kept_in_the_failed_table() {
    let directory = TempDir::new("fatal");
    let store = open_migrated(&directory.store());
    let user = Uuid::from_u128(2);
    block_on(store.write(move |tx| push(tx, Ping { user_id: user, note: "fatal".to_owned() }))).expect("push");
    let shutdown = Shutdown::new();
    run_runner(&store, &shutdown, RetryWorker, 1, 120);
    assert_eq!(queue_health(&store, "jobs").expect("health").failed, 1);
}

#[test]
fn successful_jobs_release_their_dedup_key() {
    let directory = TempDir::new("dedup");
    let store = open_migrated(&directory.store());
    let user = Uuid::from_u128(3);
    block_on(store.write(move |tx| push(tx, Ping { user_id: user, note: "ok".to_owned() }))).expect("push");
    let shutdown = Shutdown::new();
    run_runner(&store, &shutdown, RetryWorker, 1, 80);
    let outcome = block_on(store.write(move |tx| push(tx, Ping { user_id: user, note: "again".to_owned() }))).expect("push again");
    assert_eq!(outcome, PushOutcome::Inserted);
}

struct GateWorker {
    started: Mutex<Option<mpsc::Sender<()>>>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl QueueWorker for GateWorker {
    fn dispatch(
        &self,
        _cx: JobCx,
        ordinal: u16,
        payload: QueuePayload,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = JobResult> + Send + '_>> {
        let started = self.started.lock().ok().and_then(|mut guard| guard.take());
        let release = &self.release;
        Box::pin(async move {
            let job: Ping = apsa_codec::from_slice(&payload).map_err(|error| JobError::Fatal { reason: error.to_string() })?;
            if ordinal != 1 {
                return Ok(());
            }
            if job.note != "retry" {
                return Ok(());
            }
            if let Some(started) = started {
                let _ = started.send(());
            }
            loop {
                {
                    let receiver = release.lock().map_err(|_| JobError::Fatal { reason: "lock".to_owned() })?;
                    match receiver.try_recv() {
                        Ok(()) | Err(mpsc::TryRecvError::Disconnected) => break,
                        Err(mpsc::TryRecvError::Empty) => {}
                    }
                }
                async_io::Timer::after(Duration::from_millis(1)).await;
            }
            Err(JobError::Retry { reason: "retry after release".to_owned() })
        })
    }
}

#[test]
fn retry_is_superseded_by_a_newer_dedup_owner() {
    let directory = TempDir::new("supersede");
    let store = open_migrated(&directory.store());
    let user = Uuid::from_u128(9);
    block_on(store.write(move |tx| push(tx, Ping { user_id: user, note: "retry".to_owned() }))).expect("push a");
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let worker = GateWorker { started: Mutex::new(Some(started_tx)), release: Mutex::new(release_rx) };
    let shutdown = Shutdown::new();
    let runner_store = store.clone();
    let runner_shutdown = shutdown.clone();
    let handle = std::thread::spawn(move || run_runner(&runner_store, &runner_shutdown, worker, 1, 400));
    started_rx.recv_timeout(Duration::from_secs(2)).expect("job started");
    let outcome = block_on(store.write(move |tx| push(tx, Ping { user_id: user, note: "new".to_owned() }))).expect("push b");
    assert_eq!(outcome, PushOutcome::Inserted);
    release_tx.send(()).expect("release");
    for _ in 0..200 {
        let health = queue_health(&store, "jobs").expect("health");
        if health.pending == 0 && health.running == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    shutdown.trigger();
    handle.join().expect("runner");
    let health = queue_health(&store, "jobs").expect("health");
    assert_eq!(health.failed, 0);
    assert_eq!(health.pending, 0);
    assert_eq!(health.running, 0);
}

#[test]
fn shutdown_waits_for_active_jobs() {
    let directory = TempDir::new("shutdown");
    let store = open_migrated(&directory.store());
    block_on(store.write(move |tx| push(tx, Work { value: 1 }))).expect("push");
    let shutdown = Shutdown::new();
    let seen = seen();
    run_runner(&store, &shutdown, CollectWorker { seen: Arc::clone(&seen), slow_ms: 40 }, 1, 10);
    assert_eq!(seen.lock().expect("lock").len(), 1);
    assert_eq!(queue_health(&store, "jobs").expect("health").running, 0);
}

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use apsa_core::{BoxError, Shutdown, Tasks};
use async_executor::Executor;
use async_io::Timer;
use futures_lite::future::{block_on, pending};

fn sleep(ms: u64) -> Timer {
    Timer::after(Duration::from_millis(ms))
}

fn executor() -> Arc<Executor<'static>> {
    Arc::new(Executor::new())
}

fn succeed() -> Result<(), BoxError> {
    Ok(())
}

fn fail(message: &'static str) -> Result<(), BoxError> {
    Err(Box::new(io::Error::other(message)))
}

#[test]
fn report_collects_failures_and_only_counts_exceeded_grace() {
    let executor = executor();
    let tasks = Tasks::new(Arc::clone(&executor), Shutdown::new());
    tasks.spawn("quick", async { succeed() });
    tasks.spawn("hanging", async { pending::<Result<(), BoxError>>().await });
    tasks.spawn("broken", async { fail("bad") });

    let report = block_on(executor.run(tasks.join_with_grace_ms(30)));
    assert_eq!(report.failures().len(), 1);
    assert_eq!(report.failures()[0].name(), "broken");
    assert_eq!(report.failures()[0].error().to_string(), "bad");
    assert_eq!(report.timed_out(), 1);
}

#[test]
fn join_with_zero_grace_does_not_wait() {
    let executor = executor();
    let tasks = Tasks::new(Arc::clone(&executor), Shutdown::new());
    tasks.spawn("hanging", async { pending::<Result<(), BoxError>>().await });

    let report = block_on(executor.run(tasks.join_with_grace_ms(0)));
    assert_eq!(report.timed_out(), 1);
    assert!(report.failures().is_empty());
}

#[test]
fn timed_out_tasks_are_detached_not_cancelled() {
    let executor = executor();
    let tasks = Tasks::new(Arc::clone(&executor), Shutdown::new());
    let completed = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&completed);
    tasks.spawn("slow", async move {
        sleep(40).await;
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });

    let report = block_on(executor.run(tasks.join_with_grace_ms(5)));
    assert_eq!(report.timed_out(), 1);
    block_on(executor.run(async {
        sleep(80).await;
    }));
    assert_eq!(completed.load(Ordering::SeqCst), 1);
}

#[test]
fn shutdown_does_not_cancel_spawned_tasks() {
    let executor = executor();
    let shutdown = Shutdown::new();
    let tasks = Tasks::new(Arc::clone(&executor), shutdown.clone());
    let completed = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&completed);
    tasks.spawn("finisher", async move {
        sleep(30).await;
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });

    let report = block_on(executor.run(async {
        sleep(5).await;
        shutdown.trigger();
        tasks.join_with_grace_ms(1_000).await
    }));
    assert!(report.failures().is_empty());
    assert_eq!(report.timed_out(), 0);
    assert_eq!(completed.load(Ordering::SeqCst), 1);
}

#[test]
fn periodic_first_run_waits_for_the_period() {
    let executor = executor();
    let tasks = Tasks::new(Arc::clone(&executor), Shutdown::new());
    let runs = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&runs);
    let wake = tasks.every_ms("ticker", 40, move || {
        let counter = Arc::clone(&counter);
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    });

    block_on(executor.run(async {
        sleep(10).await;
        assert_eq!(runs.load(Ordering::SeqCst), 0);
        sleep(60).await;
        assert!(runs.load(Ordering::SeqCst) >= 1);
        wake.stop();
    }));
}

#[test]
fn periodic_measures_the_delay_after_each_run() {
    let executor = executor();
    let shutdown = Shutdown::new();
    let tasks = Tasks::new(Arc::clone(&executor), shutdown.clone());
    let starts = Arc::new(Mutex::new(Vec::new()));
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let run_starts = Arc::clone(&starts);
    let run_active = Arc::clone(&active);
    let run_peak = Arc::clone(&peak);
    let _wake = tasks.every_ms("ticker", 10, move || {
        let starts = Arc::clone(&run_starts);
        let active = Arc::clone(&run_active);
        let peak = Arc::clone(&run_peak);
        async move {
            let current = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(current, Ordering::SeqCst);
            if let Ok(mut starts) = starts.lock() {
                starts.push(Instant::now());
            }
            sleep(20).await;
            active.fetch_sub(1, Ordering::SeqCst);
            Ok(())
        }
    });

    let report = block_on(executor.run(async {
        sleep(120).await;
        shutdown.trigger();
        tasks.join_with_grace_ms(1_000).await
    }));

    let starts = starts.lock().map(|starts| starts.clone()).unwrap_or_default();
    assert!(report.failures().is_empty());
    assert_eq!(report.timed_out(), 0);
    assert_eq!(peak.load(Ordering::SeqCst), 1);
    assert!(starts.len() >= 2);
    for pair in starts.windows(2) {
        assert!(pair[1].duration_since(pair[0]) >= Duration::from_millis(25), "runs started {:?} apart", pair[1].duration_since(pair[0]));
    }
}

#[test]
fn wake_runs_immediately_and_stop_is_one_way() {
    let executor = executor();
    let tasks = Tasks::new(Arc::clone(&executor), Shutdown::new());
    let runs = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&runs);
    let wake = tasks.every_ms("ticker", 60_000, move || {
        let counter = Arc::clone(&counter);
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    });

    block_on(executor.run(async {
        sleep(20).await;
        assert_eq!(runs.load(Ordering::SeqCst), 0);
        wake.wake();
        sleep(80).await;
        assert!(runs.load(Ordering::SeqCst) >= 1);
        wake.stop();
        assert!(wake.is_stopped());
        let stopped_at = runs.load(Ordering::SeqCst);
        wake.wake();
        sleep(40).await;
        assert_eq!(runs.load(Ordering::SeqCst), stopped_at);
    }));
}

#[test]
fn periodic_failures_reach_the_report() {
    let executor = executor();
    let shutdown = Shutdown::new();
    let tasks = Tasks::new(Arc::clone(&executor), shutdown.clone());
    let _wake = tasks.every_ms("failing", 10, || async { fail("nope") });

    let report = block_on(executor.run(async {
        sleep(60).await;
        shutdown.trigger();
        tasks.join_with_grace_ms(1_000).await
    }));
    assert!(!report.failures().is_empty());
    assert_eq!(report.failures()[0].name(), "failing");
    assert_eq!(report.failures()[0].error().to_string(), "nope");
    assert_eq!(report.timed_out(), 0);
}

#[test]
fn stopping_before_the_first_run_prevents_it() {
    let executor = executor();
    let tasks = Tasks::new(Arc::clone(&executor), Shutdown::new());
    let runs = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&runs);
    let wake = tasks.every_ms("ticker", 10, move || {
        let counter = Arc::clone(&counter);
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    });
    wake.stop();

    block_on(executor.run(async {
        sleep(60).await;
    }));
    assert_eq!(runs.load(Ordering::SeqCst), 0);
}

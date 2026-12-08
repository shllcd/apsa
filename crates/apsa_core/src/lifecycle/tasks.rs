use std::fmt;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_executor::{Executor, Task};
use event_listener::{Event, EventListener};
use futures_lite::future::or;

use super::shutdown::Shutdown;
use super::time;
use crate::error::BoxError;

#[derive(Clone)]
pub struct Tasks {
    inner: Arc<TasksInner>,
}

struct TasksInner {
    executor: Arc<Executor<'static>>,
    shutdown: Shutdown,
    completion: Event,
    state: Mutex<TasksState>,
}

#[derive(Default)]
struct TasksState {
    handles: Vec<Task<()>>,
    failures: Vec<TaskFailure>,
    active: usize,
}

#[derive(Debug)]
pub struct TasksReport {
    failures: Vec<TaskFailure>,
    timed_out: usize,
}

impl TasksReport {
    #[must_use]
    pub fn failures(&self) -> &[TaskFailure] {
        &self.failures
    }

    #[must_use]
    pub fn timed_out(&self) -> usize {
        self.timed_out
    }

    #[must_use]
    pub fn into_failures(self) -> Vec<TaskFailure> {
        self.failures
    }
}

#[derive(Debug)]
pub struct TaskFailure {
    name: &'static str,
    error: BoxError,
}

impl TaskFailure {
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    #[must_use]
    pub fn error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
        &*self.error
    }
}

impl fmt::Display for TaskFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.error)
    }
}

impl std::error::Error for TaskFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.error)
    }
}

#[derive(Clone, Debug)]
pub struct Wake {
    inner: Arc<WakeInner>,
}

#[derive(Debug)]
struct WakeInner {
    stopped: AtomicBool,
    event: Event,
}

impl Wake {
    fn new() -> Self {
        Self { inner: Arc::new(WakeInner { stopped: AtomicBool::new(false), event: Event::new() }) }
    }

    pub fn wake(&self) {
        self.inner.event.notify(usize::MAX);
    }

    pub fn stop(&self) {
        if !self.inner.stopped.swap(true, Ordering::SeqCst) {
            self.inner.event.notify(usize::MAX);
        }
    }

    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.inner.stopped.load(Ordering::SeqCst)
    }

    fn listen(&self) -> EventListener {
        self.inner.event.listen()
    }
}

impl Tasks {
    #[must_use]
    pub fn new(executor: Arc<Executor<'static>>, shutdown: Shutdown) -> Self {
        Self { inner: Arc::new(TasksInner { executor, shutdown, completion: Event::new(), state: Mutex::new(TasksState::default()) }) }
    }

    pub fn spawn<F>(&self, name: &'static str, task: F)
    where
        F: Future<Output = Result<(), BoxError>> + Send + 'static,
    {
        self.spawn_task(name, task);
    }

    pub fn every_ms<F, Fut>(&self, name: &'static str, period_ms: u64, run: F) -> Wake
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), BoxError>> + Send + 'static,
    {
        let wake = Wake::new();
        let inner = Arc::clone(&self.inner);
        let run = Arc::new(run);
        let task_wake = wake.clone();
        let task = async move {
            while !inner.shutdown.is_triggered() && !task_wake.is_stopped() {
                if next_tick(&inner.shutdown, &task_wake, period_ms).await.is_stopped() {
                    break;
                }
                if inner.shutdown.is_triggered() || task_wake.is_stopped() {
                    break;
                }
                if let Err(error) = run().await {
                    inner.record_failure(name, error);
                }
            }
            Ok::<(), BoxError>(())
        };
        self.spawn_task(name, task);
        wake
    }

    pub async fn join_with_grace_ms(self, grace_ms: u64) -> TasksReport {
        let active = {
            let mut state = lock(&self.inner.state);
            prune(&mut state);
            state.active
        };
        if active > 0 {
            let _outcome = time::within_ms(grace_ms, self.inner.wait_for_idle()).await;
        }
        let (failures, timed_out, handles) = {
            let mut state = lock(&self.inner.state);
            let failures = std::mem::take(&mut state.failures);
            let handles = std::mem::take(&mut state.handles);
            (failures, state.active, handles)
        };
        for handle in handles {
            handle.detach();
        }
        TasksReport { failures, timed_out }
    }

    fn spawn_task<F>(&self, name: &'static str, task: F)
    where
        F: Future<Output = Result<(), BoxError>> + Send + 'static,
    {
        let inner = Arc::clone(&self.inner);
        let tracked = async move {
            let outcome = task.await;
            inner.complete(name, outcome);
        };
        {
            let mut state = lock(&self.inner.state);
            prune(&mut state);
            state.active += 1;
        }
        let handle = self.inner.executor.spawn(tracked);
        lock(&self.inner.state).handles.push(handle);
    }
}

impl TasksInner {
    fn complete(&self, name: &'static str, outcome: Result<(), BoxError>) {
        if let Err(error) = outcome {
            self.record_failure(name, error);
        }
        let mut state = lock(&self.state);
        state.active = state.active.saturating_sub(1);
        drop(state);
        self.completion.notify(usize::MAX);
    }

    fn record_failure(&self, name: &'static str, error: BoxError) {
        lock(&self.state).failures.push(TaskFailure { name, error });
    }

    async fn wait_for_idle(&self) {
        loop {
            if self.is_idle() {
                return;
            }
            let listener = self.completion.listen();
            if self.is_idle() {
                return;
            }
            listener.await;
        }
    }

    fn is_idle(&self) -> bool {
        lock(&self.state).active == 0
    }
}

enum Tick {
    Elapsed,
    Woken,
    Stopped,
}

impl Tick {
    fn is_stopped(&self) -> bool {
        matches!(self, Self::Stopped)
    }
}

async fn next_tick(shutdown: &Shutdown, wake: &Wake, period_ms: u64) -> Tick {
    let listener = wake.listen();
    if wake.is_stopped() || shutdown.is_triggered() {
        return Tick::Stopped;
    }
    let elapsed = async move {
        time::sleep_ms(period_ms).await;
        Tick::Elapsed
    };
    let woken = async move {
        listener.await;
        Tick::Woken
    };
    let stopped = async {
        shutdown.wait().await;
        Tick::Stopped
    };
    or(or(elapsed, woken), stopped).await
}

fn prune(state: &mut TasksState) {
    state.handles.retain(|handle| !handle.is_finished());
}

fn lock(state: &Mutex<TasksState>) -> MutexGuard<'_, TasksState> {
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}

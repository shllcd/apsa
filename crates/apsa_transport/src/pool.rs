use std::future::Future;
use std::mem::DropGuard;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use apsa_core::{Code, Ctx, RpcError};
use async_io::Timer;
use event_listener::{Event, EventListener};
use futures_lite::future;

pub(crate) struct Pool<C> {
    inner: Arc<PoolInner<C>>,
}

struct PoolInner<C> {
    max_conns: usize,
    keep_alive_ms: u64,
    state: Mutex<State<C>>,
    available: Event,
}

struct State<C> {
    idle: Vec<Idle<C>>,
    live: usize,
}

struct Idle<C> {
    conn: C,
    last_used: Instant,
}

pub(crate) struct Lease<C> {
    pool: Pool<C>,
    conn: Option<C>,
    is_reusable: bool,
}

impl<C> Clone for Pool<C> {
    fn clone(&self) -> Self {
        Self { inner: Arc::clone(&self.inner) }
    }
}

impl<C> Pool<C> {
    pub(crate) fn new(max_conns: usize, keep_alive_ms: u64) -> Self {
        Self {
            inner: Arc::new(PoolInner {
                max_conns: max_conns.max(1),
                keep_alive_ms,
                state: Mutex::new(State { idle: Vec::new(), live: 0 }),
                available: Event::new(),
            }),
        }
    }

    pub(crate) fn insert(&self, conn: C) {
        let mut state = lock(&self.inner.state);
        state.live += 1;
        state.idle.push(Idle { conn, last_used: Instant::now() });
        drop(state);
        self.inner.available.notify(usize::MAX);
    }

    pub(crate) async fn acquire<F, Factory>(&self, cx: &Ctx, factory: F) -> Result<Lease<C>, RpcError>
    where
        F: FnOnce() -> Factory,
        Factory: Future<Output = Result<C, RpcError>>,
    {
        loop {
            let waiter = {
                let mut state = lock(&self.inner.state);
                while let Some(idle) = state.idle.pop() {
                    let age_ms = u64::try_from(idle.last_used.elapsed().as_millis()).unwrap_or(u64::MAX);
                    if age_ms <= self.inner.keep_alive_ms {
                        return Ok(self.lease(idle.conn));
                    }
                    state.live = state.live.saturating_sub(1);
                }
                if state.live < self.inner.max_conns {
                    state.live += 1;
                    None
                } else {
                    Some(self.inner.available.listen())
                }
            };
            match waiter {
                None => return self.open(factory).await,
                Some(listener) => self.wait(cx, listener).await?,
            }
        }
    }

    async fn open<Factory>(&self, factory: impl FnOnce() -> Factory) -> Result<Lease<C>, RpcError>
    where
        Factory: Future<Output = Result<C, RpcError>>,
    {
        let inner = Arc::clone(&self.inner);
        let reservation = DropGuard::new((), move |()| inner.discard());
        let conn = factory().await?;
        DropGuard::dismiss(reservation);
        Ok(self.lease(conn))
    }

    async fn wait(&self, cx: &Ctx, listener: EventListener) -> Result<(), RpcError> {
        let Some(deadline) = cx.deadline() else {
            listener.await;
            return Ok(());
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(exhausted());
        }
        let timed_out = future::or(
            async {
                listener.await;
                false
            },
            async {
                Timer::after(remaining).await;
                true
            },
        )
        .await;
        if timed_out { Err(exhausted()) } else { Ok(()) }
    }

    fn lease(&self, conn: C) -> Lease<C> {
        Lease { pool: self.clone(), conn: Some(conn), is_reusable: false }
    }

    fn release(&self, conn: C) {
        let mut state = lock(&self.inner.state);
        state.idle.push(Idle { conn, last_used: Instant::now() });
        drop(state);
        self.inner.available.notify(usize::MAX);
    }

    fn discard(&self) {
        let mut state = lock(&self.inner.state);
        state.live = state.live.saturating_sub(1);
        drop(state);
        self.inner.available.notify(usize::MAX);
    }
}

impl<C> PoolInner<C> {
    fn discard(&self) {
        let mut state = lock(&self.state);
        state.live = state.live.saturating_sub(1);
        drop(state);
        self.available.notify(usize::MAX);
    }
}

impl<C> Lease<C> {
    pub(crate) fn conn(&mut self) -> Result<&mut C, RpcError> {
        self.conn.as_mut().ok_or_else(|| RpcError::new(Code::Internal, "connection is already released"))
    }

    pub(crate) fn mark_reusable(&mut self) {
        self.is_reusable = true;
    }
}

impl<C> Drop for Lease<C> {
    fn drop(&mut self) {
        let Some(conn) = self.conn.take() else {
            return;
        };
        if self.is_reusable {
            self.pool.release(conn);
        } else {
            self.pool.discard();
        }
    }
}

fn lock<C>(state: &Mutex<State<C>>) -> MutexGuard<'_, State<C>> {
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn exhausted() -> RpcError {
    RpcError::new(Code::DeadlineExceeded, "connection pool exhausted before the deadline")
}

use std::future::Future;
use std::num::NonZeroUsize;
use std::sync::Arc;

use apsa_core::{Ctx, Layer, RpcError, Service};
use apsa_wire::{Request, Response};
use async_lock::Semaphore;

#[derive(Clone, Debug)]
pub struct ConcurrencyLimit {
    max_concurrent: NonZeroUsize,
    permits: Arc<Semaphore>,
}

impl ConcurrencyLimit {
    #[must_use]
    pub fn new(max_concurrent: NonZeroUsize) -> Self {
        Self { max_concurrent, permits: Arc::new(Semaphore::new(max_concurrent.get())) }
    }

    #[must_use]
    pub const fn max_concurrent(&self) -> NonZeroUsize {
        self.max_concurrent
    }
}

impl<S: Service> Layer<S> for ConcurrencyLimit {
    type Output = ConcurrencyLimitService<S>;

    fn layer(self, inner: S) -> Self::Output {
        ConcurrencyLimitService { inner, permits: self.permits }
    }
}

pub struct ConcurrencyLimitService<S> {
    inner: S,
    permits: Arc<Semaphore>,
}

impl<S: Service> Service for ConcurrencyLimitService<S> {
    fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a {
        let permits = Arc::clone(&self.permits);
        async move {
            let permit = permits.acquire_arc().await;
            let result = self.inner.call(cx, req).await;
            drop(permit);
            result
        }
    }
}

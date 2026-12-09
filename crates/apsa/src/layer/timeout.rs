use std::future::Future;

use apsa_core::{Ctx, Layer, RpcError, Service, deadline};
use apsa_wire::{Request, Response};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeout {
    timeout_ms: u64,
}

impl Timeout {
    #[must_use]
    pub const fn new(timeout_ms: u64) -> Self {
        Self { timeout_ms }
    }

    #[must_use]
    pub const fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }
}

impl<S: Service> Layer<S> for Timeout {
    type Output = TimeoutService<S>;

    fn layer(self, inner: S) -> Self::Output {
        TimeoutService { inner, timeout_ms: self.timeout_ms }
    }
}

pub struct TimeoutService<S> {
    inner: S,
    timeout_ms: u64,
}

impl<S: Service> Service for TimeoutService<S> {
    fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a {
        let timeout_ms = cx.remaining_ms().map_or(self.timeout_ms, |remaining_ms| remaining_ms.min(self.timeout_ms));
        let cx = cx.with_timeout_ms(timeout_ms);
        async move { deadline::within(&cx, self.inner.call(&cx, req)).await }
    }
}

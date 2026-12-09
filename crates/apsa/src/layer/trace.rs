use std::future::Future;

use apsa_core::{Ctx, Layer, RpcError, Service};
use apsa_wire::{Request, Response};

#[derive(Clone, Copy, Debug, Default)]
pub struct Trace;

impl Trace {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl<S: Service> Layer<S> for Trace {
    type Output = TraceService<S>;

    fn layer(self, inner: S) -> Self::Output {
        TraceService { inner }
    }
}

pub struct TraceService<S> {
    inner: S,
}

impl<S: Service> Service for TraceService<S> {
    fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a {
        let cx = match req.request_id {
            Some(request_id) => cx.with_request_id(request_id),
            None => cx.clone(),
        };
        let cx = cx.with_service(&req.service).with_method(&req.method);
        async move { self.inner.call(&cx, req).await }
    }
}

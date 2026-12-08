use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use apsa_wire::{Request, Response};

use crate::context::Ctx;
use crate::error::RpcError;

pub trait Service: Send + Sync + 'static {
    fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a;
}

pub trait Routable: Service {
    const NAME: &'static str;
}

pub trait Layer<S> {
    type Output: Service;

    fn layer(self, inner: S) -> Self::Output;
}

type ErasedFuture<'a> = Pin<Box<dyn Future<Output = Result<Response, RpcError>> + Send + 'a>>;

trait ErasedService: Send + Sync + 'static {
    fn call_erased<'a>(&'a self, cx: &'a Ctx, req: Request) -> ErasedFuture<'a>;
}

impl<S: Service> ErasedService for S {
    fn call_erased<'a>(&'a self, cx: &'a Ctx, req: Request) -> ErasedFuture<'a> {
        Box::pin(self.call(cx, req))
    }
}

#[derive(Clone)]
pub struct DynService {
    inner: Arc<dyn ErasedService>,
}

impl DynService {
    #[must_use]
    pub fn new<S: Service>(service: S) -> Self {
        let inner: Arc<dyn ErasedService> = Arc::new(service);
        Self { inner }
    }
}

impl Service for DynService {
    fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a {
        self.inner.call_erased(cx, req)
    }
}

impl fmt::Debug for DynService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DynService").finish_non_exhaustive()
    }
}

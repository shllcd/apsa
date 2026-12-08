#![expect(dead_code, reason = "shared by several test binaries that each use a subset")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use apsa_core::{Code, Ctx, DynService, Layer, Routable, Router, RpcError, Service};
use apsa_transport::Channel;
use apsa_wire::{Metadata, Request, Response};
use async_io::Timer;
use bytes::Bytes;

pub const SERVICE: &str = "test.v1.Echo";
pub const FLAKY: &str = "test.v1.Flaky";

pub struct Echo;

impl Routable for Echo {
    const NAME: &'static str = SERVICE;
}

impl Service for Echo {
    async fn call(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        match req.method.as_str() {
            "Echo" => Ok(Response { headers: Metadata::new(), body: Ok(req.body) }),
            "Headers" => Ok(Response::ok(Bytes::from(cx.metadata().count().to_string()))),
            "Fail" => Err(RpcError::new(Code::NotFound, "missing").with_detail(&7u32)),
            "Unavailable" => Err(RpcError::new(Code::Unavailable, "busy").with_retry_after_ms(1)),
            "Delay" => {
                Timer::after(Duration::from_millis(200)).await;
                Ok(Response::ok(Bytes::from_static(b"slow")))
            }
            _ => Err(RpcError::new(Code::Unimplemented, "unknown method")),
        }
    }
}

pub struct Flaky {
    attempts: Arc<AtomicUsize>,
    failures: usize,
}

impl Flaky {
    pub fn new(failures: usize) -> Self {
        Self { attempts: Arc::new(AtomicUsize::new(0)), failures }
    }
}

impl Routable for Flaky {
    const NAME: &'static str = FLAKY;
}

impl Service for Flaky {
    async fn call(&self, _cx: &Ctx, _req: Request) -> Result<Response, RpcError> {
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        if attempt <= self.failures {
            Err(RpcError::new(Code::Unavailable, "flaky").with_retry_after_ms(1))
        } else {
            Ok(Response::ok(Bytes::from(attempt.to_string())))
        }
    }
}

pub fn router(failures: usize) -> (Router, Arc<AtomicUsize>) {
    let flaky = Flaky::new(failures);
    let attempts = Arc::clone(&flaky.attempts);
    (Router::new().mount(Echo).mount(flaky), attempts)
}

#[derive(Clone)]
pub struct Tag(pub &'static str);

pub struct Tagged {
    tag: &'static str,
    inner: DynService,
}

impl Layer<DynService> for Tag {
    type Output = Tagged;

    fn layer(self, inner: DynService) -> Tagged {
        Tagged { tag: self.0, inner }
    }
}

impl Service for Tagged {
    async fn call(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let mut response = self.inner.call(cx, req).await?;
        if let Ok(current) = &response.body {
            let mut bytes = current.to_vec();
            bytes.extend_from_slice(self.tag.as_bytes());
            response.body = Ok(Bytes::from(bytes));
        }
        Ok(response)
    }
}

pub async fn call(channel: &Channel, cx: &Ctx, service: &str, method: &str, body: &[u8]) -> Result<Response, RpcError> {
    let mut headers = Metadata::new();
    for (name, value) in cx.metadata() {
        headers.insert(name.clone(), value.clone());
    }
    let request = Request {
        service: service.to_owned(),
        method: method.to_owned(),
        method_id: None,
        request_id: Some(cx.request_id()),
        timeout_ms: cx.remaining_ms(),
        headers,
        body: Bytes::copy_from_slice(body),
    };
    channel.call(cx, request).await
}

pub fn body(response: &Response) -> String {
    match &response.body {
        Ok(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        Err(error) => error.message.clone(),
    }
}

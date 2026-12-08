#![expect(dead_code, reason = "shared by several test binaries that each use a subset")]

use std::future::Future;

use apsa_core::{Ctx, DynService, Layer, Routable, RpcError, Service};
use apsa_wire::{Metadata, Request, Response};
use bytes::Bytes;

#[derive(Clone, Copy)]
pub struct Marker(pub u64);

pub fn request(service: &str, method: &str) -> Request {
    Request {
        service: service.to_owned(),
        method: method.to_owned(),
        method_id: None,
        request_id: None,
        timeout_ms: None,
        headers: Metadata::new(),
        body: Bytes::new(),
    }
}

pub fn body(response: Response) -> String {
    match response.body {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => error.message,
    }
}

macro_rules! static_service {
    ($ty:ident, $route:literal, $body:literal) => {
        pub struct $ty;

        impl Routable for $ty {
            const NAME: &'static str = $route;
        }

        impl Service for $ty {
            fn call<'a>(&'a self, _cx: &'a Ctx, _req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a {
                async move { Ok(Response::ok(Bytes::from_static($body.as_bytes()))) }
            }
        }
    };
}

static_service!(Alpha, "alpha", "alpha");
static_service!(Beta, "beta", "beta");
static_service!(DupA, "dup", "dup-a");
static_service!(DupB, "dup", "dup-b");

pub struct Echo;

impl Routable for Echo {
    const NAME: &'static str = "echo";
}

impl Service for Echo {
    async fn call<'a>(&'a self, cx: &'a Ctx, _req: Request) -> Result<Response, RpcError> {
        let marker = cx.ext::<Marker>().map_or(0, |marker| marker.0);
        Ok(Response::ok(Bytes::from(marker.to_string())))
    }
}

pub struct Mirror;

impl Routable for Mirror {
    const NAME: &'static str = "mirror";
}

impl Service for Mirror {
    async fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> Result<Response, RpcError> {
        let marker = cx.ext::<Marker>().map_or(0, |marker| marker.0);
        let body = format!("{}|{}|{}|{marker}", req.service, req.method, String::from_utf8_lossy(&req.body));
        Ok(Response::ok(Bytes::from(body)))
    }
}

pub struct Fail;

impl Routable for Fail {
    const NAME: &'static str = "fail";
}

impl Service for Fail {
    async fn call<'a>(&'a self, _cx: &'a Ctx, _req: Request) -> Result<Response, RpcError> {
        Err(RpcError::new(apsa_core::Code::NotFound, "missing"))
    }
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
    async fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> Result<Response, RpcError> {
        let mut response = self.inner.call(cx, req).await?;
        if let Ok(current) = &response.body {
            let mut bytes = current.to_vec();
            bytes.extend_from_slice(self.tag.as_bytes());
            response.body = Ok(Bytes::from(bytes));
        }
        Ok(response)
    }
}

#[derive(Clone, Copy)]
pub struct Sprinkle;

pub struct Sprinkled {
    inner: DynService,
}

impl Layer<DynService> for Sprinkle {
    type Output = Sprinkled;

    fn layer(self, inner: DynService) -> Sprinkled {
        Sprinkled { inner }
    }
}

impl Service for Sprinkled {
    async fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> Result<Response, RpcError> {
        self.inner.call(&cx.with_ext(Marker(7)), req).await
    }
}

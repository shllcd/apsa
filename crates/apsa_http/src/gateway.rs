use apsa_codec::wire::Reader;
use apsa_core::{Ctx, Router, RpcError, Service, deadline};
use apsa_wire::{MetadataLimits, Request, Response, WireErrorResponse};
use bytes::Bytes;
use uuid::Uuid;

use crate::error::HttpError;
use crate::head::{HeadLimits, RequestHead, ResponseHead};
use crate::metadata;
use crate::route::Route;
use crate::status::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpLimits {
    pub max_message_bytes: usize,
    pub max_head_bytes: usize,
    pub metadata: MetadataLimits,
    pub idle_timeout_ms: u64,
}

impl Default for HttpLimits {
    fn default() -> Self {
        Self { max_message_bytes: 4 * 1024 * 1024, max_head_bytes: 16 * 1024, metadata: MetadataLimits::default(), idle_timeout_ms: 60_000 }
    }
}

impl HttpLimits {
    pub(crate) fn head_limits(&self) -> HeadLimits {
        HeadLimits { max_head_bytes: self.max_head_bytes, metadata: self.metadata }
    }
}

#[derive(Debug, Clone)]
pub struct HttpGateway {
    router: Router,
    limits: HttpLimits,
}

impl HttpGateway {
    #[must_use]
    pub fn new(router: Router, limits: HttpLimits) -> Self {
        Self { router, limits }
    }

    #[must_use]
    pub fn router(&self) -> &Router {
        &self.router
    }

    #[must_use]
    pub fn limits(&self) -> &HttpLimits {
        &self.limits
    }

    pub(crate) async fn handle(&self, head: &RequestHead, body: &[u8]) -> HttpResponse {
        let (head_request_id, projected) = match metadata::project_request_headers(head.headers()) {
            Ok(projected) => projected,
            Err(error) => return failure(&error, Uuid::now_v7()),
        };
        let Some(route) = Route::parse(head.target()) else {
            let error = HttpError::InvalidRoute { target: head.target().to_owned() };
            return failure(&error, head_request_id.unwrap_or_else(Uuid::now_v7));
        };
        let mut envelope = match Request::decode_from(&mut Reader::new(body), &self.limits.metadata) {
            Ok(envelope) => envelope,
            Err(error) => {
                let request_id = head_request_id.unwrap_or_else(Uuid::now_v7);
                return HttpResponse::from_error(Status::BAD_REQUEST, RpcError::from(error).to_wire(), request_id);
            }
        };
        let request_id = head_request_id.or(envelope.request_id).unwrap_or_else(Uuid::now_v7);
        if envelope.service != route.service() || envelope.method != route.method() {
            return failure(&HttpError::RouteMismatch, request_id);
        }
        for (name, value) in projected.iter() {
            envelope.headers.insert(name.clone(), value.clone());
        }
        let cx = Ctx::from_request(&envelope).with_request_id(request_id).with_service(&envelope.service).with_method(&envelope.method);
        let response = match deadline::within(&cx, self.router.call(&cx, envelope)).await {
            Ok(response) => response,
            Err(error) => Response::error(error.to_wire()),
        };
        HttpResponse::from_wire(&response, request_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    head: ResponseHead,
    body: Bytes,
}

impl HttpResponse {
    #[must_use]
    pub fn status(&self) -> Status {
        self.head.status()
    }

    #[must_use]
    pub fn body(&self) -> &Bytes {
        &self.body
    }

    pub(crate) fn from_wire(response: &Response, request_id: Uuid) -> Self {
        let (status, retry_after_ms) = match &response.body {
            Ok(_) => (Status::OK, None),
            Err(error) => (Status::from_code(error.code), error.retry_after_ms),
        };
        Self::build(status, retry_after_ms, response, request_id)
    }

    pub(crate) fn from_error(status: Status, error: WireErrorResponse, request_id: Uuid) -> Self {
        let retry_after_ms = error.retry_after_ms;
        Self::build(status, retry_after_ms, &Response::error(error), request_id)
    }

    pub(crate) fn into_parts(self) -> (ResponseHead, Bytes) {
        (self.head, self.body)
    }

    fn build(status: Status, retry_after_ms: Option<u64>, response: &Response, request_id: Uuid) -> Self {
        let headers = metadata::project_response_headers(&response.headers);
        let body = Bytes::from(apsa_codec::to_vec(response));
        Self { head: ResponseHead::new(status, body.len(), retry_after_ms, request_id, headers), body }
    }
}

fn failure(error: &HttpError, request_id: Uuid) -> HttpResponse {
    HttpResponse::from_error(error.status(), error.to_wire(), request_id)
}

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use apsa_codec::wire::Reader;
use apsa_core::{Ctx, DynService, Layer, Router, RpcError, Service, deadline};
use apsa_wire::{Kind, Request, Response};
use async_io::Timer;
use async_net::TcpStream;
#[cfg(all(feature = "uds", unix))]
use async_net::unix::UnixStream;
use futures_io::{AsyncRead, AsyncWrite};

use crate::ChannelError;
use crate::endpoint::Endpoint;
use crate::frame::{read_frame, write_frame};
use crate::limits::Limits;
use crate::pool::Pool;
use crate::retry::RetryPolicy;
use crate::time::{self, Completion};
#[cfg(feature = "tls")]
pub(crate) use crate::tls::ClientTls;
#[cfg(not(feature = "tls"))]
#[derive(Clone)]
pub(crate) struct ClientTls;

pub(crate) type BoxStream = Box<dyn ByteStream>;

pub(crate) trait ByteStream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T> ByteStream for T where T: AsyncRead + AsyncWrite + Send + Unpin {}

#[derive(Clone)]
pub struct Channel {
    inner: Inner,
}

#[derive(Clone)]
pub(crate) enum Inner {
    InProcess(Router),
    Network(NetworkChannel),
    #[cfg(feature = "http")]
    Http(HttpChannel),
    Layered(DynService),
}

impl Channel {
    #[must_use]
    pub fn in_process(router: Router) -> Self {
        Self { inner: Inner::InProcess(router) }
    }

    #[must_use]
    pub fn builder(endpoint: Endpoint) -> crate::ChannelBuilder {
        crate::ChannelBuilder::new(endpoint)
    }

    pub fn layer<L>(self, layer: L) -> Self
    where
        L: Layer<DynService> + Send + Sync + 'static,
    {
        Self { inner: Inner::Layered(DynService::new(layer.layer(DynService::new(self)))) }
    }

    pub async fn call(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        match &self.inner {
            Inner::InProcess(router) => deadline::within(cx, router.call(cx, req)).await,
            Inner::Network(network) => deadline::within(cx, network.call(cx, req)).await,
            #[cfg(feature = "http")]
            Inner::Http(http) => deadline::within(cx, http.call(cx, req)).await,
            Inner::Layered(service) => service.call(cx, req).await,
        }
    }

    pub(crate) fn from_inner(inner: Inner) -> Self {
        Self { inner }
    }
}

impl std::fmt::Debug for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Channel").finish_non_exhaustive()
    }
}

impl Service for Channel {
    fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a {
        Channel::call(self, cx, req)
    }
}

#[derive(Clone)]
pub(crate) struct NetworkChannel {
    endpoint: Endpoint,
    timeout_ms: u64,
    retry: RetryPolicy,
    limits: Limits,
    pool: Pool<BoxStream>,
    next_call_id: Arc<AtomicU64>,
    tls: Option<ClientTls>,
}

#[derive(Clone)]
#[cfg(feature = "http")]
pub(crate) struct HttpChannel {
    endpoint: Endpoint,
    timeout_ms: u64,
    retry: RetryPolicy,
    http_limits: apsa_http::HttpLimits,
    pool: Pool<BoxStream>,
    tls: Option<ClientTls>,
}

impl NetworkChannel {
    pub(crate) fn new(endpoint: Endpoint, timeout_ms: u64, retry: RetryPolicy, pool: Pool<BoxStream>, tls: Option<ClientTls>) -> Self {
        let limits = Limits::default();
        Self { endpoint, timeout_ms, retry, limits, pool, next_call_id: Arc::new(AtomicU64::new(0)), tls }
    }

    async fn open(&self) -> Result<BoxStream, ChannelError> {
        open_stream(&self.endpoint, self.tls.as_ref(), self.timeout_ms).await
    }

    async fn call(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let mut attempt_number = 1;
        loop {
            match self.attempt(cx, req.clone()).await {
                Ok(response) => return Ok(response),
                Err(error) => match self.retry.retry_delay_ms(attempt_number, cx, &error) {
                    Some(delay_ms) => {
                        if delay_ms > 0 {
                            Timer::after(std::time::Duration::from_millis(delay_ms)).await;
                        }
                        attempt_number += 1;
                    }
                    None => return Err(error),
                },
            }
        }
    }

    async fn attempt(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let budget_ms = attempt_budget_ms(cx, self.timeout_ms);
        if budget_ms == 0 {
            return Err(exceeded());
        }
        match time::within_ms(budget_ms, self.exchange(cx, req)).await {
            Completion::Finished(result) => result,
            Completion::TimedOut => Err(exceeded()),
        }
    }

    async fn exchange(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let mut lease = self.pool.acquire(cx, || async { self.open().await.map_err(RpcError::from) }).await?;
        let call_id = self.next_call_id();
        let body = apsa_codec::to_vec(&req);
        {
            let stream = lease.conn()?;
            write_frame(stream, Kind::Request, call_id, &body, self.limits.max_message_bytes).await?;
        }
        let frame = {
            let stream = lease.conn()?;
            match read_frame(stream, self.limits.max_message_bytes).await {
                Ok(Some(frame)) => frame,
                Ok(None) => return Err(RpcError::new(apsa_core::Code::Unavailable, "connection closed before the response")),
                Err(error) => return Err(error.error),
            }
        };
        if frame.kind != Kind::Response {
            return Err(RpcError::new(apsa_core::Code::Protocol, "expected a response frame"));
        }
        if frame.call_id != call_id {
            return Err(RpcError::new(apsa_core::Code::Protocol, "response call id does not match the request"));
        }
        let response = Response::decode_from(&mut Reader::new(&frame.body), &self.limits.metadata).map_err(RpcError::from)?;
        lease.mark_reusable();
        into_result(response)
    }

    fn next_call_id(&self) -> u64 {
        loop {
            let call_id = self.next_call_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            if call_id != 0 {
                return call_id;
            }
        }
    }
}

#[cfg(feature = "http")]
impl HttpChannel {
    pub(crate) fn new(
        endpoint: Endpoint,
        timeout_ms: u64,
        retry: RetryPolicy,
        http_limits: apsa_http::HttpLimits,
        pool: Pool<BoxStream>,
        tls: Option<ClientTls>,
    ) -> Self {
        Self { endpoint, timeout_ms, retry, http_limits, pool, tls }
    }

    async fn open(&self) -> Result<BoxStream, ChannelError> {
        open_stream(&self.endpoint, self.tls.as_ref(), self.timeout_ms).await
    }

    async fn call(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let mut attempt_number = 1;
        loop {
            match self.attempt(cx, req.clone()).await {
                Ok(response) => return Ok(response),
                Err(error) => match self.retry.retry_delay_ms(attempt_number, cx, &error) {
                    Some(delay_ms) => {
                        if delay_ms > 0 {
                            Timer::after(std::time::Duration::from_millis(delay_ms)).await;
                        }
                        attempt_number += 1;
                    }
                    None => return Err(error),
                },
            }
        }
    }

    async fn attempt(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let budget_ms = attempt_budget_ms(cx, self.timeout_ms);
        if budget_ms == 0 {
            return Err(exceeded());
        }
        match time::within_ms(budget_ms, self.exchange(cx, req)).await {
            Completion::Finished(result) => result,
            Completion::TimedOut => Err(exceeded()),
        }
    }

    async fn exchange(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let mut lease = self.pool.acquire(cx, || async { self.open().await.map_err(RpcError::from) }).await?;
        let exchanged = {
            let stream = lease.conn()?;
            apsa_http::exchange(&mut *stream, cx, req, &self.http_limits).await
        };
        let exchanged = match exchanged {
            Ok(exchanged) => exchanged,
            Err(error) => return Err(http_error(error)),
        };
        if exchanged.is_reusable {
            lease.mark_reusable();
        }
        into_result(exchanged.response)
    }
}

#[cfg(feature = "http")]
fn http_error(error: apsa_http::HttpError) -> RpcError {
    let code = if matches!(error, apsa_http::HttpError::Io(_)) { apsa_core::Code::Unavailable } else { error.code() };
    RpcError::new(code, error.to_string())
}

fn into_result(response: Response) -> Result<Response, RpcError> {
    match &response.body {
        Err(error) => Err(RpcError::from(error.clone())),
        Ok(_) => Ok(response),
    }
}

pub(crate) fn attempt_budget_ms(cx: &Ctx, timeout_ms: u64) -> u64 {
    match cx.remaining_ms() {
        Some(remaining_ms) => remaining_ms.min(timeout_ms),
        None => timeout_ms,
    }
}

fn exceeded() -> RpcError {
    RpcError::new(apsa_core::Code::DeadlineExceeded, "deadline exceeded")
}

pub(crate) async fn open_stream(endpoint: &Endpoint, tls: Option<&ClientTls>, timeout_ms: u64) -> Result<BoxStream, ChannelError> {
    #[cfg(not(feature = "tls"))]
    let _ = tls;
    let budget_ms = timeout_ms.max(1);
    let host = endpoint_host(endpoint);
    #[cfg(not(feature = "tls"))]
    let _ = &host;
    match time::within_ms(budget_ms, connect(endpoint)).await {
        Completion::TimedOut => Err(connect_error(endpoint, std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timed out"))),
        Completion::Finished(Err(error)) => Err(connect_error(endpoint, error)),
        Completion::Finished(Ok(stream)) => {
            #[cfg(feature = "tls")]
            if let Some(tls) = tls {
                let name = match tls.server_name(&host) {
                    Ok(name) => name,
                    Err(error) => return Err(ChannelError::Tls(error)),
                };
                return match time::within_ms(budget_ms, tls.connect(name, stream)).await {
                    Completion::Finished(Ok(stream)) => Ok(Box::new(stream)),
                    Completion::Finished(Err(error)) => Err(ChannelError::Tls(error)),
                    Completion::TimedOut => {
                        Err(connect_error(endpoint, std::io::Error::new(std::io::ErrorKind::TimedOut, "handshake timed out")))
                    }
                };
            }
            Ok(stream)
        }
    }
}

async fn connect(endpoint: &Endpoint) -> Result<BoxStream, std::io::Error> {
    match endpoint {
        #[cfg(feature = "tcp")]
        Endpoint::Tcp(addr) => Ok(Box::new(TcpStream::connect(*addr).await?)),
        #[cfg(all(feature = "uds", unix))]
        Endpoint::Uds(path) => Ok(Box::new(UnixStream::connect(path).await?)),
        #[cfg(feature = "http")]
        Endpoint::Http(endpoint) => Ok(Box::new(TcpStream::connect((endpoint.host(), endpoint.port())).await?)),
        #[cfg(all(feature = "http", feature = "uds", unix))]
        Endpoint::HttpUds(path) => Ok(Box::new(UnixStream::connect(path).await?)),
    }
}

fn endpoint_host(endpoint: &Endpoint) -> String {
    match endpoint {
        #[cfg(feature = "tcp")]
        Endpoint::Tcp(addr) => addr.ip().to_string(),
        #[cfg(all(feature = "uds", unix))]
        Endpoint::Uds(_) => "localhost".to_owned(),
        #[cfg(feature = "http")]
        Endpoint::Http(endpoint) => endpoint.host().to_owned(),
        #[cfg(all(feature = "http", feature = "uds", unix))]
        Endpoint::HttpUds(_) => "localhost".to_owned(),
    }
}

fn connect_error(endpoint: &Endpoint, source: std::io::Error) -> ChannelError {
    ChannelError::Connect { endpoint: endpoint.to_string(), source: Box::new(source) }
}

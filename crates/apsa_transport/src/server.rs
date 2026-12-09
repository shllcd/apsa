#[cfg(all(feature = "uds", unix))]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use apsa_codec::wire::Reader;
use apsa_core::{BoxError, Code, Ctx, Router, RpcError, Service, Shutdown, Tasks, deadline};
use apsa_wire::{Kind, Request, Response};
use async_executor::Executor;
use async_io::Timer;
use async_lock::{Mutex as AsyncMutex, Semaphore};
#[cfg(any(feature = "tcp", feature = "http"))]
use async_net::TcpListener;
#[cfg(all(feature = "uds", unix))]
use async_net::unix::UnixListener;
use event_listener::Event;
use futures_lite::future;

use crate::channel::BoxStream;
use crate::error::ServerError;
use crate::frame::{self, write_frame};
use crate::limits::Limits;
#[cfg(feature = "tls")]
use crate::tls::{ServerTls, TlsServerConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Binary,
    Http,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenerAddr {
    #[cfg(any(feature = "tcp", feature = "http"))]
    Tcp { addr: std::net::SocketAddr, protocol: Protocol },
    #[cfg(all(feature = "uds", unix))]
    Uds { path: PathBuf, protocol: Protocol },
}

#[cfg(feature = "http")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpListener {
    #[cfg(any(feature = "tcp", feature = "http"))]
    Tcp(std::net::SocketAddr),
    #[cfg(all(feature = "uds", unix))]
    Uds(PathBuf),
}

#[cfg(feature = "http")]
#[derive(Clone)]
pub struct HttpConfig {
    pub listener: HttpListener,
    pub router: Router,
}

#[cfg(feature = "http")]
impl HttpConfig {
    #[must_use]
    pub fn tcp(addr: std::net::SocketAddr, router: Router) -> Self {
        Self { listener: HttpListener::Tcp(addr), router }
    }

    #[cfg(all(feature = "uds", unix))]
    #[must_use]
    pub fn uds(path: impl Into<PathBuf>, router: Router) -> Self {
        Self { listener: HttpListener::Uds(path.into()), router }
    }

    #[cfg(feature = "tls")]
    fn is_tcp(&self) -> bool {
        #[cfg(any(feature = "tcp", feature = "http"))]
        {
            matches!(self.listener, HttpListener::Tcp(_))
        }
        #[cfg(not(any(feature = "tcp", feature = "http")))]
        {
            false
        }
    }
}

pub struct Server {
    executor: Arc<Executor<'static>>,
    router: Router,
    listeners: Vec<Spec>,
    limits: Limits,
    shutdown: Shutdown,
    #[cfg(feature = "tls")]
    tls: Option<TlsServerConfig>,
}

enum Spec {
    Binary(Address),
    #[cfg(feature = "http")]
    Http(HttpConfig),
}

enum Address {
    #[cfg(any(feature = "tcp", feature = "http"))]
    Tcp(std::net::SocketAddr),
    #[cfg(all(feature = "uds", unix))]
    Uds(PathBuf),
}

pub struct Bound {
    executor: Arc<Executor<'static>>,
    router: Router,
    listeners: Vec<BoundListener>,
    limits: Limits,
    shutdown: Shutdown,
    #[cfg(feature = "tls")]
    tls: Option<ServerTls>,
}

struct BoundListener {
    socket: BoundSocket,
    protocol: Protocol,
    addr: ListenerAddr,
    #[cfg(feature = "http")]
    gateway: Option<apsa_http::HttpGateway>,
    #[cfg(all(feature = "uds", unix))]
    #[expect(dead_code, reason = "owns the socket path cleanup until the listener is dropped")]
    path: Option<UdsPath>,
}

enum BoundSocket {
    #[cfg(any(feature = "tcp", feature = "http"))]
    Tcp(TcpListener),
    #[cfg(all(feature = "uds", unix))]
    Uds(UnixListener),
}

#[cfg(all(feature = "uds", unix))]
struct UdsPath {
    path: PathBuf,
}

impl Server {
    #[must_use]
    pub fn new(executor: Arc<Executor<'static>>, router: Router) -> Self {
        Self {
            executor,
            router,
            listeners: Vec::new(),
            limits: Limits::default(),
            shutdown: Shutdown::new(),
            #[cfg(feature = "tls")]
            tls: None,
        }
    }

    #[cfg(feature = "tcp")]
    #[must_use]
    pub fn listen_tcp(mut self, addr: std::net::SocketAddr) -> Self {
        self.listeners.push(Spec::Binary(Address::Tcp(addr)));
        self
    }

    #[cfg(all(feature = "uds", unix))]
    #[must_use]
    pub fn listen_uds(mut self, path: impl Into<PathBuf>) -> Self {
        self.listeners.push(Spec::Binary(Address::Uds(path.into())));
        self
    }

    #[cfg(feature = "http")]
    #[must_use]
    pub fn listen_http(mut self, config: HttpConfig) -> Self {
        self.listeners.push(Spec::Http(config));
        self
    }

    #[cfg(feature = "tls")]
    #[must_use]
    pub fn with_tls(mut self, tls: TlsServerConfig) -> Self {
        self.tls = Some(tls);
        self
    }

    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    #[must_use]
    pub fn with_shutdown(mut self, shutdown: Shutdown) -> Self {
        self.shutdown = shutdown;
        self
    }

    pub async fn bind(&self) -> Result<Bound, ServerError> {
        if self.listeners.is_empty() {
            return Err(ServerError::NoListener);
        }
        #[cfg(feature = "tls")]
        let tls = match &self.tls {
            Some(config) => {
                if !self.listeners.iter().any(is_tcp_spec) {
                    return Err(ServerError::TlsUnused);
                }
                Some(config.load()?)
            }
            None => None,
        };
        let mut listeners = Vec::with_capacity(self.listeners.len());
        for spec in &self.listeners {
            listeners.push(bind_listener(spec, self.router.clone(), self.limits).await?);
        }
        Ok(Bound {
            executor: Arc::clone(&self.executor),
            router: self.router.clone(),
            listeners,
            limits: self.limits,
            shutdown: self.shutdown.clone(),
            #[cfg(feature = "tls")]
            tls,
        })
    }

    pub async fn serve(self) -> Result<(), ServerError> {
        self.bind().await?.serve().await
    }
}

#[cfg(feature = "tls")]
fn is_tcp_spec(spec: &Spec) -> bool {
    match spec {
        #[cfg(any(feature = "tcp", feature = "http"))]
        Spec::Binary(Address::Tcp(_)) => true,
        #[cfg(feature = "http")]
        Spec::Http(config) => config.is_tcp(),
        _ => false,
    }
}

impl std::fmt::Debug for Bound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bound").finish_non_exhaustive()
    }
}

impl Bound {
    #[must_use]
    pub fn addrs(&self) -> Vec<ListenerAddr> {
        self.listeners.iter().map(|listener| listener.addr.clone()).collect()
    }

    pub async fn serve(self) -> Result<(), ServerError> {
        let executor = self.executor;
        let router = self.router;
        let limits = self.limits;
        let shutdown = self.shutdown;
        #[cfg(feature = "tls")]
        let tls = self.tls;
        let tasks = Tasks::new(executor, shutdown.clone());
        let failures = Failures::default();
        for listener in self.listeners {
            let handle = tasks.clone();
            let inner_tasks = tasks.clone();
            let shutdown = shutdown.clone();
            let failures = failures.clone();
            let router = router.clone();
            #[cfg(feature = "tls")]
            let tls = tls.clone();
            handle.spawn("accept", async move {
                let result = accept_loop(
                    listener,
                    inner_tasks,
                    shutdown,
                    failures.clone(),
                    router,
                    #[cfg(feature = "tls")]
                    tls,
                    limits,
                )
                .await;
                if result.is_err() {
                    failures.trigger();
                }
                result
            });
        }
        future::or(shutdown.wait(), failures.wait()).await;
        let report = tasks.join_with_grace_ms(limits.shutdown_grace_ms).await;
        let failures = report.into_failures();
        if failures.is_empty() { Ok(()) } else { Err(ServerError::Tasks(failures)) }
    }
}

async fn bind_listener(spec: &Spec, router: Router, limits: Limits) -> Result<BoundListener, ServerError> {
    #[cfg(not(feature = "http"))]
    let _ = (&router, &limits);
    match spec {
        #[cfg(any(feature = "tcp", feature = "http"))]
        Spec::Binary(Address::Tcp(addr)) => {
            let socket = TcpListener::bind(*addr).await.map_err(|source| ServerError::Bind { addr: addr.to_string(), source })?;
            let bound = socket.local_addr().map_err(|source| ServerError::Bind { addr: addr.to_string(), source })?;
            Ok(BoundListener {
                socket: BoundSocket::Tcp(socket),
                protocol: Protocol::Binary,
                addr: ListenerAddr::Tcp { addr: bound, protocol: Protocol::Binary },
                #[cfg(feature = "http")]
                gateway: None,
                #[cfg(all(feature = "uds", unix))]
                path: None,
            })
        }
        #[cfg(all(feature = "uds", unix))]
        Spec::Binary(Address::Uds(path)) => {
            let (socket, guard) = bind_uds(path.clone()).await?;
            Ok(BoundListener {
                socket: BoundSocket::Uds(socket),
                protocol: Protocol::Binary,
                addr: ListenerAddr::Uds { path: path.clone(), protocol: Protocol::Binary },
                #[cfg(feature = "http")]
                gateway: None,
                path: Some(guard),
            })
        }
        #[cfg(feature = "http")]
        Spec::Http(config) => bind_http(config, router, limits).await,
    }
}

#[cfg(feature = "http")]
async fn bind_http(config: &HttpConfig, _router: Router, limits: Limits) -> Result<BoundListener, ServerError> {
    let gateway = apsa_http::HttpGateway::new(config.router.clone(), limits.into());
    match &config.listener {
        #[cfg(any(feature = "tcp", feature = "http"))]
        HttpListener::Tcp(addr) => {
            let socket = TcpListener::bind(*addr).await.map_err(|source| ServerError::Bind { addr: addr.to_string(), source })?;
            let bound = socket.local_addr().map_err(|source| ServerError::Bind { addr: addr.to_string(), source })?;
            Ok(BoundListener {
                socket: BoundSocket::Tcp(socket),
                protocol: Protocol::Http,
                addr: ListenerAddr::Tcp { addr: bound, protocol: Protocol::Http },
                gateway: Some(gateway),
                #[cfg(all(feature = "uds", unix))]
                path: None,
            })
        }
        #[cfg(all(feature = "uds", unix))]
        HttpListener::Uds(path) => {
            let (socket, guard) = bind_uds(path.clone()).await?;
            Ok(BoundListener {
                socket: BoundSocket::Uds(socket),
                protocol: Protocol::Http,
                addr: ListenerAddr::Uds { path: path.clone(), protocol: Protocol::Http },
                gateway: Some(gateway),
                path: Some(guard),
            })
        }
    }
}

async fn accept_loop(
    listener: BoundListener,
    tasks: Tasks,
    shutdown: Shutdown,
    failures: Failures,
    router: Router,
    #[cfg(feature = "tls")] tls: Option<ServerTls>,
    limits: Limits,
) -> Result<(), BoxError> {
    loop {
        let accepted = future::or(async { Some(accept(&listener.socket).await) }, async {
            shutdown.wait().await;
            None
        })
        .await;
        let Some(result) = accepted else {
            return Ok(());
        };
        let stream = result?;
        start_connection(ConnectionTask {
            tasks: tasks.clone(),
            failures: failures.clone(),
            stream,
            is_tcp: listener.is_tcp(),
            #[cfg(feature = "tls")]
            tls: tls.clone(),
            protocol: listener.protocol,
            #[cfg(feature = "http")]
            gateway: listener.gateway.clone(),
            router: router.clone(),
            limits,
            shutdown: shutdown.clone(),
        });
    }
}

impl BoundListener {
    fn is_tcp(&self) -> bool {
        #[cfg(any(feature = "tcp", feature = "http"))]
        {
            matches!(self.socket, BoundSocket::Tcp(_))
        }
        #[cfg(not(any(feature = "tcp", feature = "http")))]
        {
            false
        }
    }
}

async fn accept(socket: &BoundSocket) -> Result<BoxStream, std::io::Error> {
    match socket {
        #[cfg(any(feature = "tcp", feature = "http"))]
        BoundSocket::Tcp(listener) => {
            let (stream, _) = listener.accept().await?;
            Ok(Box::new(stream))
        }
        #[cfg(all(feature = "uds", unix))]
        BoundSocket::Uds(listener) => {
            let (stream, _) = listener.accept().await?;
            Ok(Box::new(stream))
        }
    }
}

struct ConnectionTask {
    tasks: Tasks,
    failures: Failures,
    stream: BoxStream,
    is_tcp: bool,
    #[cfg(feature = "tls")]
    tls: Option<ServerTls>,
    protocol: Protocol,
    #[cfg(feature = "http")]
    gateway: Option<apsa_http::HttpGateway>,
    router: Router,
    limits: Limits,
    shutdown: Shutdown,
}

fn start_connection(connection: ConnectionTask) {
    let ConnectionTask {
        tasks,
        failures,
        #[cfg_attr(not(feature = "tls"), expect(unused_mut, reason = "mutated only when TLS wraps the stream"))]
        mut stream,
        is_tcp,
        #[cfg(feature = "tls")]
        tls,
        protocol,
        #[cfg(feature = "http")]
        gateway,
        router,
        limits,
        shutdown,
    } = connection;
    let failures = failures.clone();
    let handle = tasks.clone();
    let tasks = tasks.clone();
    handle.spawn("connection", async move {
        let _ = &failures;
        #[cfg(feature = "tls")]
        if is_tcp && let Some(tls) = tls {
            stream = match tls.accept(stream).await {
                Ok(stream) => Box::new(stream),
                Err(_) => return Ok(()),
            };
        }
        #[cfg(not(feature = "tls"))]
        let _ = is_tcp;
        match protocol {
            Protocol::Binary => {
                let _ = serve_binary(stream, router, limits, shutdown, tasks).await;
            }
            Protocol::Http => {
                #[cfg(feature = "http")]
                if let Some(gateway) = gateway {
                    let _ = apsa_http::serve_connection(stream, &gateway, &shutdown).await;
                }
                #[cfg(not(feature = "http"))]
                let _ = stream;
            }
        }
        Ok(())
    });
}
async fn serve_binary(stream: BoxStream, router: Router, limits: Limits, shutdown: Shutdown, tasks: Tasks) -> Result<(), BoxError> {
    let (mut read_half, write_half) = futures_lite::io::split(stream);
    let write_half = Arc::new(AsyncMutex::new(write_half));
    let permits = Arc::new(Semaphore::new(limits.max_concurrent_requests_per_conn.max(1)));
    let in_flight = Arc::new(InFlight::new());
    loop {
        if shutdown.is_triggered() {
            break;
        }
        let waited = future::or(
            future::or(async { Waited::Frame(frame::read_frame(&mut read_half, limits.max_message_bytes).await) }, async {
                Timer::after(Duration::from_millis(limits.idle_timeout_ms)).await;
                Waited::Idle
            }),
            async {
                shutdown.wait().await;
                Waited::Shutdown
            },
        )
        .await;
        match waited {
            Waited::Idle | Waited::Shutdown => break,
            Waited::Frame(Ok(None)) => break,
            Waited::Frame(Err(error)) => {
                if let Some(call_id) = error.call_id {
                    write_protocol_error(&write_half, call_id, error.error, limits.max_message_bytes).await;
                }
                break;
            }
            Waited::Frame(Ok(Some(frame))) => {
                if frame.kind != Kind::Request {
                    write_protocol_error(&write_half, frame.call_id, protocol_error("expected a request frame"), limits.max_message_bytes)
                        .await;
                    break;
                }
                let request = match Request::decode_from(&mut Reader::new(&frame.body), &limits.metadata) {
                    Ok(request) => request,
                    Err(error) => {
                        write_protocol_error(&write_half, frame.call_id, RpcError::from(error), limits.max_message_bytes).await;
                        break;
                    }
                };
                let permit = permits.acquire_arc().await;
                in_flight.begin();
                let cx = Ctx::from_request(&request).with_service(&request.service).with_method(&request.method);
                let router = router.clone();
                let write_half = Arc::clone(&write_half);
                let in_flight = Arc::clone(&in_flight);
                let call_id = frame.call_id;
                let max_message_bytes = limits.max_message_bytes;
                tasks.spawn("request", async move {
                    let response = match deadline::within(&cx, router.call(&cx, request)).await {
                        Ok(response) => response,
                        Err(error) => Response::error(error.to_wire()),
                    };
                    let body = apsa_codec::to_vec(&response);
                    let result = {
                        let mut write_half = write_half.lock().await;
                        write_frame(&mut *write_half, Kind::Response, call_id, &body, max_message_bytes).await
                    };
                    drop(permit);
                    in_flight.end();
                    result.map_err(|error| Box::new(error) as BoxError)
                });
            }
        }
    }
    in_flight.wait().await;
    Ok(())
}

async fn write_protocol_error(
    write_half: &Arc<AsyncMutex<futures_lite::io::WriteHalf<BoxStream>>>,
    call_id: u64,
    error: RpcError,
    max_message_bytes: usize,
) {
    let response = Response::error(error.to_wire());
    let body = apsa_codec::to_vec(&response);
    let mut write_half = write_half.lock().await;
    let _ = write_frame(&mut *write_half, Kind::Response, call_id, &body, max_message_bytes).await;
}

fn protocol_error(message: &str) -> RpcError {
    RpcError::new(Code::Protocol, message)
}

enum Waited {
    Frame(Result<Option<frame::OwnedFrame>, frame::FrameError>),
    Idle,
    Shutdown,
}

struct InFlight {
    count: Mutex<usize>,
    done: Event,
}

impl InFlight {
    fn new() -> Self {
        Self { count: Mutex::new(0), done: Event::new() }
    }

    fn begin(&self) {
        *lock(&self.count) += 1;
    }

    fn end(&self) {
        let mut count = lock(&self.count);
        *count = count.saturating_sub(1);
        let is_done = *count == 0;
        drop(count);
        if is_done {
            self.done.notify(usize::MAX);
        }
    }

    async fn wait(&self) {
        loop {
            if *lock(&self.count) == 0 {
                return;
            }
            let listener = self.done.listen();
            if *lock(&self.count) == 0 {
                return;
            }
            listener.await;
        }
    }
}

#[derive(Clone, Default)]
struct Failures {
    inner: Arc<FailuresInner>,
}

#[derive(Default)]
struct FailuresInner {
    failed: AtomicBool,
    event: Event,
}

impl Failures {
    fn trigger(&self) {
        if !self.inner.failed.swap(true, Ordering::SeqCst) {
            self.inner.event.notify(usize::MAX);
        }
    }

    async fn wait(&self) {
        if self.inner.failed.load(Ordering::SeqCst) {
            return;
        }
        let listener = self.inner.event.listen();
        if self.inner.failed.load(Ordering::SeqCst) {
            return;
        }
        listener.await;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(all(feature = "uds", unix))]
async fn bind_uds(path: PathBuf) -> Result<(UnixListener, UdsPath), ServerError> {
    use std::os::unix::fs::FileTypeExt;

    match std::fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_socket() => {
            std::fs::remove_file(&path).map_err(|source| ServerError::Bind { addr: path.display().to_string(), source })?;
        }
        Ok(_) => return Err(ServerError::SocketPathOccupied { path }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => return Err(ServerError::Bind { addr: path.display().to_string(), source }),
    }
    let listener = UnixListener::bind(&path).map_err(|source| ServerError::Bind { addr: path.display().to_string(), source })?;
    Ok((listener, UdsPath { path }))
}

#[cfg(all(feature = "uds", unix))]
impl Drop for UdsPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

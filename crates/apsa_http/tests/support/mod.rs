#![expect(dead_code, reason = "shared test support compiled into several test targets")]
#![expect(clippy::expect_used, reason = "test support asserts on fixtures")]

use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};
use std::time::Duration;

use apsa_core::{Code, Ctx, Routable, Router, RpcError, Service, Shutdown};
use apsa_http::{HttpExchange, HttpGateway, HttpLimits, exchange, serve_connection};
use apsa_wire::{Metadata, Request, Response};
use bytes::Bytes;
use event_listener::{Event, EventListener};
use futures_io::{AsyncRead, AsyncWrite};
use futures_lite::future;

struct Queue {
    bytes: VecDeque<u8>,
    is_closed: bool,
}

struct Pair {
    a: Mutex<Queue>,
    b: Mutex<Queue>,
    event: Event,
}

pub struct Duplex {
    pair: Arc<Pair>,
    is_a: bool,
    listener: Option<EventListener>,
}

pub fn duplex() -> (Duplex, Duplex) {
    let pair = Arc::new(Pair {
        a: Mutex::new(Queue { bytes: VecDeque::new(), is_closed: false }),
        b: Mutex::new(Queue { bytes: VecDeque::new(), is_closed: false }),
        event: Event::new(),
    });
    let a = Duplex { pair: Arc::clone(&pair), is_a: true, listener: None };
    let b = Duplex { pair, is_a: false, listener: None };
    (a, b)
}

fn queue(pair: &Pair, is_a: bool) -> MutexGuard<'_, Queue> {
    let queue = if is_a { &pair.a } else { &pair.b };
    queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl AsyncRead for Duplex {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut [u8]) -> Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        loop {
            {
                let mut incoming = queue(&this.pair, this.is_a);
                if !incoming.bytes.is_empty() {
                    let len = buf.len().min(incoming.bytes.len());
                    for slot in buf.iter_mut().take(len) {
                        *slot = incoming.bytes.pop_front().unwrap_or_default();
                    }
                    return Poll::Ready(Ok(len));
                }
                if incoming.is_closed {
                    return Poll::Ready(Ok(0));
                }
                if this.listener.is_none() {
                    this.listener = Some(this.pair.event.listen());
                }
            }
            let listener = this.listener.as_mut().expect("listener is registered");
            if Pin::new(listener).poll(cx).is_pending() {
                return Poll::Pending;
            }
            this.listener = None;
        }
    }
}

impl AsyncWrite for Duplex {
    fn poll_write(self: Pin<&mut Self>, _cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        queue(&this.pair, !this.is_a).bytes.extend(buf);
        this.pair.event.notify(usize::MAX);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        queue(&self.pair, !self.is_a).is_closed = true;
        self.pair.event.notify(usize::MAX);
        Poll::Ready(Ok(()))
    }
}

impl Drop for Duplex {
    fn drop(&mut self) {
        queue(&self.pair, !self.is_a).is_closed = true;
        self.pair.event.notify(usize::MAX);
    }
}

pub struct Notes {
    shutdown: Arc<Shutdown>,
}

impl Notes {
    pub fn new(shutdown: Arc<Shutdown>) -> Self {
        Self { shutdown }
    }
}

impl Service for Notes {
    async fn call(&self, cx: &Ctx, request: Request) -> Result<Response, RpcError> {
        match request.method.as_str() {
            "Echo" => {
                let mut headers = Metadata::new();
                for (name, value) in cx.metadata() {
                    headers.insert(name.clone(), value.clone());
                }
                Ok(Response { headers, body: Ok(request.body) })
            }
            "Fail" => {
                let code = Code::from_u8(request.body.first().copied().unwrap_or(Code::Internal.as_u8()));
                Err(RpcError::new(code, "boom").with_retry_after_ms(1500).with_detail(&7u32))
            }
            "Sleep" => {
                async_io::Timer::after(Duration::from_millis(200)).await;
                Ok(Response::ok(Bytes::from_static(b"slow")))
            }
            "Drain" => {
                self.shutdown.trigger();
                Ok(Response::ok(Bytes::from_static(b"drained")))
            }
            _ => Err(RpcError::new(Code::Unimplemented, "unknown method")),
        }
    }
}

impl Routable for Notes {
    const NAME: &'static str = "notes.v1.Notes";
}

pub fn gateway(limits: HttpLimits) -> HttpGateway {
    let shutdown = Arc::new(Shutdown::new());
    HttpGateway::new(Router::new().mount(Notes::new(shutdown)), limits)
}

pub fn gateway_with(shutdown: Arc<Shutdown>, limits: HttpLimits) -> HttpGateway {
    HttpGateway::new(Router::new().mount(Notes::new(shutdown)), limits)
}

pub fn request(method: &str) -> Request {
    Request {
        service: "notes.v1.Notes".to_owned(),
        method: method.to_owned(),
        method_id: None,
        request_id: None,
        timeout_ms: None,
        headers: Metadata::new(),
        body: Bytes::new(),
    }
}

pub async fn call(gateway: &HttpGateway, cx: &Ctx, request: Request) -> HttpExchange {
    let shutdown = Arc::new(Shutdown::new());
    call_with(gateway, &shutdown, cx, request).await
}

pub async fn call_with(gateway: &HttpGateway, shutdown: &Shutdown, cx: &Ctx, request: Request) -> HttpExchange {
    let (client, server) = duplex();
    let limits = *gateway.limits();
    let exchanged = exchange(client, cx, request, &limits);
    let served = serve_connection(server, gateway, shutdown);
    let (exchanged, served) = future::zip(exchanged, served).await;
    served.expect("gateway failed");
    exchanged.expect("exchange failed")
}

pub async fn raw(gateway: &HttpGateway, bytes: Vec<u8>) -> Vec<u8> {
    let shutdown = Shutdown::new();
    raw_with(gateway, &shutdown, bytes).await
}

pub async fn raw_with(gateway: &HttpGateway, shutdown: &Shutdown, bytes: Vec<u8>) -> Vec<u8> {
    let (mut client, server) = duplex();
    let served = async {
        serve_connection(server, gateway, shutdown).await.expect("gateway failed");
    };
    let talk = async {
        futures_lite::io::AsyncWriteExt::write_all(&mut client, &bytes).await.expect("write failed");
        futures_lite::io::AsyncWriteExt::flush(&mut client).await.expect("flush failed");
        let mut response = Vec::new();
        futures_lite::io::AsyncReadExt::read_to_end(&mut client, &mut response).await.expect("read failed");
        response
    };
    let ((), response) = future::zip(served, talk).await;
    response
}

pub fn raw_bytes(first_line: &str, headers: &[(&str, String)], body: &[u8]) -> Vec<u8> {
    let mut head = format!("{first_line}\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

pub fn base_headers(content_length: usize) -> Vec<(&'static str, String)> {
    vec![
        ("host", "localhost".to_owned()),
        ("content-type", "application/apsa".to_owned()),
        ("accept", "application/apsa".to_owned()),
        ("x-apsa-version", "1".to_owned()),
        ("content-length", content_length.to_string()),
    ]
}

pub fn request_line(target: &str) -> String {
    format!("POST {target} HTTP/1.1")
}

pub fn envelope(method: &str) -> Vec<u8> {
    apsa_codec::to_vec(&request(method))
}

pub fn head_end(bytes: &[u8]) -> usize {
    bytes.windows(4).position(|window| window == b"\r\n\r\n").map_or(0, |index| index + 4)
}

pub fn head_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..head_end(bytes)]).into_owned()
}

pub fn status_line(bytes: &[u8]) -> String {
    head_text(bytes).lines().next().unwrap_or_default().to_owned()
}

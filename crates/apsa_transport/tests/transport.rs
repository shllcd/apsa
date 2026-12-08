#![expect(clippy::expect_used, reason = "test harness")]

mod support;

use std::sync::Arc;

use apsa_core::{Code, Ctx, Shutdown};
use apsa_transport::{Channel, Endpoint, ListenerAddr, RetryPolicy, Server};
use async_executor::Executor;
use futures_lite::future;

fn executor() -> Arc<Executor<'static>> {
    Arc::new(Executor::new())
}

async fn tcp_server(executor: &Arc<Executor<'static>>, shutdown: &Shutdown, failures: usize) -> std::net::SocketAddr {
    let (router, _) = support::router(failures);
    let server =
        Server::new(Arc::clone(executor), router).listen_tcp("127.0.0.1:0".parse().expect("loopback")).with_shutdown(shutdown.clone());
    let bound = server.bind().await.expect("bind");
    match bound.addrs().remove(0) {
        ListenerAddr::Tcp { addr, .. } => {
            executor.spawn(async move { bound.serve().await }).detach();
            addr
        }
        _ => unreachable!(),
    }
}

#[test]
fn in_process_round_trip() {
    future::block_on(async {
        let (router, _) = support::router(0);
        let channel = Channel::in_process(router);
        let cx = Ctx::new();
        let response = support::call(&channel, &cx, support::SERVICE, "Echo", b"hello").await.expect("echo");
        assert_eq!(support::body(&response), "hello");
        let error = support::call(&channel, &cx, support::SERVICE, "Fail", b"").await.expect_err("domain error");
        assert_eq!(error.code(), Code::NotFound);
        assert_eq!(error.detail::<u32>().expect("detail"), 7);
        let missing = support::call(&channel, &cx, "test.v1.Missing", "Call", b"").await.expect_err("unknown service");
        assert_eq!(missing.code(), Code::Unimplemented);
    });
}

#[test]
fn in_process_deadline() {
    future::block_on(async {
        let (router, _) = support::router(0);
        let channel = Channel::in_process(router);
        let cx = Ctx::new().with_timeout_ms(20);
        let error = support::call(&channel, &cx, support::SERVICE, "Delay", b"").await.expect_err("deadline");
        assert_eq!(error.code(), Code::DeadlineExceeded);
    });
}

#[test]
fn in_process_layers_apply_once() {
    future::block_on(async {
        let (router, _) = support::router(0);
        let channel = Channel::in_process(router).layer(support::Tag("inner")).layer(support::Tag("outer"));
        let cx = Ctx::new();
        let response = support::call(&channel, &cx, support::SERVICE, "Echo", b"x").await.expect("echo");
        assert_eq!(support::body(&response), "xinnerouter");
    });
}

#[test]
fn tcp_round_trip_and_errors() {
    let executor = executor();
    future::block_on(executor.run(async {
        let shutdown = Shutdown::new();
        let addr = tcp_server(&executor, &shutdown, 0).await;
        let channel = Channel::builder(Endpoint::tcp(addr)).connect().await.expect("connect");
        let cx = Ctx::new();
        let response = support::call(&channel, &cx, support::SERVICE, "Echo", b"over tcp").await.expect("echo");
        assert_eq!(support::body(&response), "over tcp");
        let second = support::call(&channel, &cx, support::SERVICE, "Echo", b"again").await.expect("echo");
        assert_eq!(support::body(&second), "again");
        let error = support::call(&channel, &cx, support::SERVICE, "Fail", b"").await.expect_err("domain error");
        assert_eq!(error.code(), Code::NotFound);
        assert_eq!(error.detail::<u32>().expect("detail"), 7);
        let missing = support::call(&channel, &cx, "test.v1.Missing", "Call", b"").await.expect_err("unknown service");
        assert_eq!(missing.code(), Code::Unimplemented);
        shutdown.trigger();
        future::yield_now().await;
        assert!(shutdown.is_triggered());
    }));
}

#[test]
fn tcp_deadline_maps_to_rpc_error() {
    let executor = executor();
    future::block_on(executor.run(async {
        let shutdown = Shutdown::new();
        let addr = tcp_server(&executor, &shutdown, 0).await;
        let channel = Channel::builder(Endpoint::tcp(addr)).timeout_ms(20).connect().await.expect("connect");
        let cx = Ctx::new();
        let error = support::call(&channel, &cx, support::SERVICE, "Delay", b"").await.expect_err("deadline");
        assert_eq!(error.code(), Code::DeadlineExceeded);
        shutdown.trigger();
    }));
}

#[test]
fn tcp_retries_only_idempotent_calls() {
    let executor = executor();
    future::block_on(executor.run(async {
        let shutdown = Shutdown::new();
        let addr = tcp_server(&executor, &shutdown, 2).await;
        let channel = Channel::builder(Endpoint::tcp(addr)).retry(RetryPolicy::fixed(5, 1)).connect().await.expect("connect");
        let cx = Ctx::new().with_idempotent(true);
        let response = support::call(&channel, &cx, support::FLAKY, "Call", b"").await.expect("retried");
        assert_eq!(support::body(&response), "3");
        let plain_addr = tcp_server(&executor, &shutdown, 2).await;
        let plain = Channel::builder(Endpoint::tcp(plain_addr)).retry(RetryPolicy::fixed(5, 1)).connect().await.expect("connect");
        let cx = Ctx::new();
        let error = support::call(&plain, &cx, support::FLAKY, "Call", b"").await.expect_err("not retried");
        assert_eq!(error.code(), Code::Unavailable);
        shutdown.trigger();
    }));
}

#[test]
fn tcp_layers_apply_on_network() {
    let executor = executor();
    future::block_on(executor.run(async {
        let shutdown = Shutdown::new();
        let addr = tcp_server(&executor, &shutdown, 0).await;
        let channel =
            Channel::builder(Endpoint::tcp(addr)).layer(support::Tag("a")).layer(support::Tag("b")).connect().await.expect("connect");
        let response = support::call(&channel, &Ctx::new(), support::SERVICE, "Echo", b"x").await.expect("echo");
        assert_eq!(support::body(&response), "xab");
        shutdown.trigger();
    }));
}

#[test]
fn tcp_graceful_shutdown_finishes_in_flight_work() {
    let executor = executor();
    future::block_on(executor.run(async {
        let shutdown = Shutdown::new();
        let (router, _) = support::router(0);
        let server = Server::new(Arc::clone(&executor), router)
            .listen_tcp("127.0.0.1:0".parse().expect("loopback"))
            .with_limits(apsa_transport::Limits { shutdown_grace_ms: 5_000, ..apsa_transport::Limits::default() })
            .with_shutdown(shutdown.clone());
        let bound = server.bind().await.expect("bind");
        let addr = match bound.addrs().remove(0) {
            ListenerAddr::Tcp { addr, .. } => addr,
            _ => unreachable!(),
        };
        let served = executor.spawn(async move { bound.serve().await });
        let channel = Channel::builder(Endpoint::tcp(addr)).connect().await.expect("connect");
        let cx = Ctx::new();
        let call = support::call(&channel, &cx, support::SERVICE, "Delay", b"");
        let trigger = async {
            async_io::Timer::after(std::time::Duration::from_millis(50)).await;
            shutdown.trigger();
        };
        let (response, ()) = future::zip(call, trigger).await;
        assert_eq!(support::body(&response.expect("in flight")), "slow");
        served.await.expect("clean shutdown");
    }));
}

#[test]
fn tcp_pool_exhaustion_is_bounded_by_the_deadline() {
    let executor = executor();
    future::block_on(executor.run(async {
        let shutdown = Shutdown::new();
        let addr = tcp_server(&executor, &shutdown, 0).await;
        let channel = Channel::builder(Endpoint::tcp(addr)).pool_size(1).connect().await.expect("connect");
        let first_cx = Ctx::new().with_timeout_ms(2_000);
        let second_cx = Ctx::new().with_timeout_ms(30);
        let first = support::call(&channel, &first_cx, support::SERVICE, "Delay", b"");
        let second = support::call(&channel, &second_cx, support::SERVICE, "Echo", b"blocked");
        let (first, second) = future::zip(first, second).await;
        assert_eq!(support::body(&first.expect("first call")), "slow");
        assert_eq!(second.expect_err("pool exhausted").code(), Code::DeadlineExceeded);
        shutdown.trigger();
    }));
}

#[cfg(all(feature = "uds", unix))]
mod uds {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use apsa_core::{Code, Ctx, Shutdown};
    use apsa_transport::{Channel, Endpoint, Server};
    use futures_lite::future;

    use super::{executor, support};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    pub fn temp_dir() -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos();
        let dir =
            PathBuf::from("/tmp").join(format!("apsa-transport-{}-{nanos}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn round_trip_and_cleanup() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir();
            let path = dir.join("service.sock");
            let shutdown = Shutdown::new();
            let (router, _) = support::router(0);
            let server = Server::new(std::sync::Arc::clone(&executor), router).listen_uds(path.clone()).with_shutdown(shutdown.clone());
            let bound = server.bind().await.expect("bind");
            executor.spawn(async move { bound.serve().await }).detach();
            assert!(path.exists());
            let channel = Channel::builder(Endpoint::uds(path.clone())).connect().await.expect("connect");
            let cx = Ctx::new();
            let response = support::call(&channel, &cx, support::SERVICE, "Echo", b"over uds").await.expect("echo");
            assert_eq!(support::body(&response), "over uds");
            let error = support::call(&channel, &cx, support::SERVICE, "Fail", b"").await.expect_err("domain");
            assert_eq!(error.code(), Code::NotFound);
            shutdown.trigger();
            drop(channel);
            for _ in 0..100 {
                if !path.exists() {
                    return;
                }
                future::yield_now().await;
            }
            panic!("socket path was not removed");
        }));
    }

    #[test]
    fn removes_a_stale_socket() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir();
            let path = dir.join("stale.sock");
            let (router, _) = support::router(0);
            let first = Server::new(std::sync::Arc::clone(&executor), router.clone()).listen_uds(path.clone());
            let bound = first.bind().await.expect("first bind");
            drop(bound);
            assert!(!path.exists());
            let second = Server::new(std::sync::Arc::clone(&executor), router).listen_uds(path.clone());
            let bound = second.bind().await.expect("second bind");
            assert!(path.exists());
            drop(bound);
        }));
    }

    #[test]
    fn rejects_an_occupied_path() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir();
            let path = dir.join("occupied");
            std::fs::write(&path, b"user data").expect("write");
            let (router, _) = support::router(0);
            let server = Server::new(std::sync::Arc::clone(&executor), router).listen_uds(path.clone());
            let error = server.bind().await.expect_err("occupied");
            assert!(matches!(error, apsa_transport::ServerError::SocketPathOccupied { .. }));
            assert_eq!(std::fs::read(&path).expect("read"), b"user data");
        }));
    }
}

#[cfg(feature = "http")]
mod http {
    use std::sync::Arc;

    use apsa_core::{Code, Ctx, Shutdown};
    use apsa_transport::{Channel, Endpoint, HttpConfig, ListenerAddr, Server};
    use futures_lite::future;

    use super::{executor, support};

    async fn http_tcp_server(executor: &Arc<async_executor::Executor<'static>>, shutdown: &Shutdown) -> std::net::SocketAddr {
        let (router, _) = support::router(0);
        let server = Server::new(Arc::clone(executor), apsa_core::Router::new())
            .listen_http(HttpConfig::tcp("127.0.0.1:0".parse().expect("loopback"), router))
            .with_shutdown(shutdown.clone());
        let bound = server.bind().await.expect("bind");
        match bound.addrs().remove(0) {
            ListenerAddr::Tcp { addr, .. } => {
                executor.spawn(async move { bound.serve().await }).detach();
                addr
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn tcp_round_trip() {
        let executor = executor();
        future::block_on(executor.run(async {
            let shutdown = Shutdown::new();
            let addr = http_tcp_server(&executor, &shutdown).await;
            let endpoint = Endpoint::http(format!("http://{addr}")).expect("endpoint");
            let channel = Channel::builder(endpoint).connect().await.expect("connect");
            let cx = Ctx::new();
            let response = support::call(&channel, &cx, support::SERVICE, "Echo", b"over http").await.expect("echo");
            assert_eq!(support::body(&response), "over http");
            let error = support::call(&channel, &cx, support::SERVICE, "Fail", b"").await.expect_err("domain");
            assert_eq!(error.code(), Code::NotFound);
            assert_eq!(error.detail::<u32>().expect("detail"), 7);
            let missing = support::call(&channel, &cx, "test.v1.Missing", "Call", b"").await.expect_err("unknown");
            assert_eq!(missing.code(), Code::Unimplemented);
            shutdown.trigger();
        }));
    }

    #[test]
    fn rejects_invalid_origins() {
        for url in ["ftp://localhost", "http://localhost/path", "http://user@localhost", "http://localhost:0", "http://"] {
            assert!(matches!(Endpoint::http(url), Err(apsa_transport::ChannelError::InvalidEndpoint { .. })), "{url}");
        }
        assert!(Endpoint::http("http://localhost/").is_ok());
        assert!(Endpoint::http("https://localhost:8443").is_ok());
    }

    #[cfg(feature = "tls")]
    #[test]
    fn tls_misuse() {
        future::block_on(async {
            let plain = Endpoint::http("http://127.0.0.1:1").expect("endpoint");
            let config = apsa_transport::TlsClientConfig { roots: apsa_transport::Roots::Webpki, server_name: None };
            let error = Channel::builder(plain).tls(config).connect().await.expect_err("misuse");
            assert!(matches!(error, apsa_transport::ChannelError::TlsMisuse));
            let secure = Endpoint::http("https://127.0.0.1:1").expect("endpoint");
            let error = Channel::builder(secure).connect().await.expect_err("misuse");
            assert!(matches!(error, apsa_transport::ChannelError::TlsMisuse));
        });
    }
}

#[cfg(all(feature = "http", feature = "uds", unix))]
mod http_uds {
    use std::sync::Arc;

    use apsa_core::{Code, Ctx, Shutdown};
    use apsa_transport::{Channel, Endpoint, HttpConfig, Server};
    use futures_lite::future;

    use super::{executor, support};

    #[test]
    fn round_trip_and_cleanup() {
        let executor = executor();
        future::block_on(executor.run(async {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_nanos();
            let dir = std::path::PathBuf::from("/tmp").join(format!("apsa-http-uds-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("dir");
            let path = dir.join("gateway.sock");
            let shutdown = Shutdown::new();
            let (router, _) = support::router(0);
            let server = Server::new(Arc::clone(&executor), apsa_core::Router::new())
                .listen_http(HttpConfig::uds(path.clone(), router))
                .with_shutdown(shutdown.clone());
            let bound = server.bind().await.expect("bind");
            executor.spawn(async move { bound.serve().await }).detach();
            let channel = Channel::builder(Endpoint::http_uds(path.clone())).connect().await.expect("connect");
            let cx = Ctx::new();
            let response = support::call(&channel, &cx, support::SERVICE, "Echo", b"over http uds").await.expect("echo");
            assert_eq!(support::body(&response), "over http uds");
            let error = support::call(&channel, &cx, support::SERVICE, "Fail", b"").await.expect_err("domain");
            assert_eq!(error.code(), Code::NotFound);
            shutdown.trigger();
            drop(channel);
            future::yield_now().await;
        }));
    }
}

#[cfg(feature = "tls")]
mod tls {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use apsa_core::{Code, Ctx, Shutdown};
    use apsa_transport::{Channel, Endpoint, ListenerAddr, Roots, Server, ServerError, TlsClientConfig, TlsServerConfig};
    use futures_lite::future;
    use rcgen::{CertificateParams, ExtendedKeyUsagePurpose, KeyPair};

    use super::{executor, support};

    pub fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_nanos();
        let dir = std::path::PathBuf::from("/tmp").join(format!("apsa-tls-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    pub fn write(path: &Path, contents: &str) {
        std::fs::write(path, contents).expect("write");
    }

    pub struct Material {
        pub cert: PathBuf,
        pub key: PathBuf,
    }

    pub fn self_signed(dir: &Path, name: &str, tag: &str) -> Material {
        let mut params = CertificateParams::new(vec![name.to_owned()]).expect("params");
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        let key = KeyPair::generate().expect("key");
        let cert = params.self_signed(&key).expect("cert");
        let cert_path = dir.join(format!("{tag}.crt"));
        let key_path = dir.join(format!("{tag}.key"));
        write(&cert_path, &cert.pem());
        write(&key_path, &key.serialize_pem());
        Material { cert: cert_path, key: key_path }
    }

    async fn start_tcp(
        executor: &Arc<async_executor::Executor<'static>>,
        shutdown: &Shutdown,
        material: &Material,
    ) -> std::net::SocketAddr {
        let (router, _) = support::router(0);
        let tls = TlsServerConfig { cert_pem: material.cert.clone(), key_pem: material.key.clone(), client_ca_pem: None };
        let server = Server::new(Arc::clone(executor), router)
            .listen_tcp("127.0.0.1:0".parse().expect("loopback"))
            .with_tls(tls)
            .with_shutdown(shutdown.clone());
        let bound = server.bind().await.expect("bind");
        match bound.addrs().remove(0) {
            ListenerAddr::Tcp { addr, .. } => {
                executor.spawn(async move { bound.serve().await }).detach();
                addr
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn handshake_succeeds_with_a_private_root() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir("ok");
            let material = self_signed(&dir, "localhost", "server");
            let shutdown = Shutdown::new();
            let addr = start_tcp(&executor, &shutdown, &material).await;
            let tls = TlsClientConfig { roots: Roots::Pem(material.cert.clone()), server_name: Some("localhost".to_owned()) };
            let channel = Channel::builder(Endpoint::tcp(addr)).tls(tls).connect().await.expect("connect");
            let cx = Ctx::new();
            let response = support::call(&channel, &cx, support::SERVICE, "Echo", b"secure").await.expect("echo");
            assert_eq!(support::body(&response), "secure");
            shutdown.trigger();
        }));
    }

    #[test]
    fn rejects_an_unknown_root() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir("root");
            let material = self_signed(&dir, "localhost", "server");
            let other = self_signed(&dir, "localhost", "other");
            let shutdown = Shutdown::new();
            let addr = start_tcp(&executor, &shutdown, &material).await;
            let tls = TlsClientConfig { roots: Roots::Pem(other.cert), server_name: Some("localhost".to_owned()) };
            let error = Channel::builder(Endpoint::tcp(addr)).tls(tls).connect().await.expect_err("untrusted");
            assert!(matches!(error, apsa_transport::ChannelError::Tls(_)));
            shutdown.trigger();
        }));
    }

    #[test]
    fn rejects_a_hostname_mismatch() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir("host");
            let material = self_signed(&dir, "other.example", "server");
            let shutdown = Shutdown::new();
            let addr = start_tcp(&executor, &shutdown, &material).await;
            let tls = TlsClientConfig { roots: Roots::Pem(material.cert.clone()), server_name: Some("localhost".to_owned()) };
            let error = Channel::builder(Endpoint::tcp(addr)).tls(tls).connect().await.expect_err("mismatch");
            assert!(matches!(error, apsa_transport::ChannelError::Tls(_)));
            shutdown.trigger();
        }));
    }

    #[test]
    fn requires_client_certificates_when_configured() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir("client-cert");
            let material = self_signed(&dir, "localhost", "server");
            let shutdown = Shutdown::new();
            let (router, _) = support::router(0);
            let tls = TlsServerConfig {
                cert_pem: material.cert.clone(),
                key_pem: material.key.clone(),
                client_ca_pem: Some(material.cert.clone()),
            };
            let server = Server::new(Arc::clone(&executor), router)
                .listen_tcp("127.0.0.1:0".parse().expect("loopback"))
                .with_tls(tls)
                .with_shutdown(shutdown.clone());
            let bound = server.bind().await.expect("bind");
            let addr = match bound.addrs().remove(0) {
                ListenerAddr::Tcp { addr, .. } => addr,
                _ => unreachable!(),
            };
            executor.spawn(async move { bound.serve().await }).detach();
            let tls = TlsClientConfig { roots: Roots::Pem(material.cert), server_name: Some("localhost".to_owned()) };
            match Channel::builder(Endpoint::tcp(addr)).tls(tls).connect().await {
                Err(apsa_transport::ChannelError::Tls(_)) => {}
                Ok(channel) => {
                    let error =
                        support::call(&channel, &Ctx::new(), support::SERVICE, "Echo", b"x").await.expect_err("client cert required");
                    assert_eq!(error.code(), Code::Unavailable);
                }
                Err(other) => panic!("unexpected error: {other}"),
            }
            shutdown.trigger();
        }));
    }

    #[cfg(all(feature = "uds", unix))]
    #[test]
    fn rejects_tls_without_a_tcp_listener() {
        let executor = executor();
        future::block_on(executor.run(async {
            let dir = temp_dir("unused");
            let material = self_signed(&dir, "localhost", "server");
            let (router, _) = support::router(0);
            let server = Server::new(Arc::clone(&executor), router).listen_uds(dir.join("plain.sock")).with_tls(TlsServerConfig {
                cert_pem: material.cert,
                key_pem: material.key,
                client_ca_pem: None,
            });
            let error = server.bind().await.expect_err("tls unused");
            assert!(matches!(error, ServerError::TlsUnused));
        }));
    }

    #[test]
    fn rejects_a_server_without_listeners() {
        let executor = executor();
        future::block_on(executor.run(async {
            let (router, _) = support::router(0);
            let server = Server::new(Arc::clone(&executor), router);
            let error = server.bind().await.expect_err("no listener");
            assert!(matches!(error, ServerError::NoListener));
        }));
    }
}

mod support;

use apsa_core::{Code, Ctx, RpcError};
use apsa_http::{HttpError, HttpExchange, HttpLimits, exchange};
use apsa_wire::{Request, Response};
use bytes::Bytes;
use futures_lite::future;
use support::{call, duplex, gateway, request};

fn limits() -> HttpLimits {
    HttpLimits { idle_timeout_ms: 10, ..HttpLimits::default() }
}

fn response_bytes(status_line: &str, content_type: Option<&str>, body: &[u8], extra: &[&str]) -> Vec<u8> {
    let mut head = format!("{status_line}\r\n");
    if let Some(content_type) = content_type {
        head.push_str(&format!("content-type: {content_type}\r\n"));
    }
    head.push_str(&format!("content-length: {}\r\nx-apsa-version: 1\r\n", body.len()));
    for header in extra {
        head.push_str(header);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn wire_response(response: &Response) -> Vec<u8> {
    response_bytes("HTTP/1.1 200 OK", Some("application/apsa"), &apsa_codec::to_vec(response), &[])
}

#[expect(clippy::expect_used, reason = "test fixture transport")]
async fn answer(response: &[u8], request: Request) -> (HttpExchange, Vec<u8>) {
    let (client, mut server) = duplex();
    let cx = Ctx::new();
    let limits = limits();
    let exchanged = exchange(client, &cx, request, &limits);
    let served = async {
        futures_lite::io::AsyncWriteExt::write_all(&mut server, response).await.expect("write failed");
        futures_lite::io::AsyncWriteExt::flush(&mut server).await.expect("flush failed");
        let mut captured = Vec::new();
        futures_lite::io::AsyncReadExt::read_to_end(&mut server, &mut captured).await.expect("read failed");
        captured
    };
    let (exchanged, captured) = future::zip(exchanged, served).await;
    (exchanged.expect("exchange failed"), captured)
}

#[test]
fn success_round_trip_is_reusable() {
    future::block_on(async {
        let mut request = request("Echo");
        request.body = Bytes::from_static(b"hello");
        let exchange = call(&gateway(limits()), &Ctx::new(), request).await;
        assert_eq!(exchange.response.body, Ok(Bytes::from_static(b"hello")));
        assert!(exchange.is_reusable);
    });
}

#[test]
fn error_envelope_round_trips() {
    future::block_on(async {
        let mut request = request("Fail");
        request.body = Bytes::from(vec![Code::Unavailable.as_u8()]);
        let exchange = call(&gateway(limits()), &Ctx::new(), request).await;
        let error = exchange.response.body.expect_err("failure envelope");
        assert_eq!(error.code, Code::Unavailable);
        assert_eq!(error.message, "boom");
        assert_eq!(error.retry_after_ms, Some(1500));
        assert_eq!(RpcError::from(error).detail::<u32>(), Ok(7));
        assert!(!exchange.is_reusable);
    });
}

#[test]
fn status_only_error_response_maps_through_the_status_table() {
    future::block_on(async {
        let body = b"<html>bad gateway</html>";
        let response = response_bytes("HTTP/1.1 502 Bad Gateway", Some("text/html"), body, &[]);
        let (exchange, _) = answer(&response, request("Echo")).await;
        let error = exchange.response.body.expect_err("failure envelope");
        assert_eq!(error.code, Code::Unavailable);
        assert!(!exchange.is_reusable);

        let response = response_bytes("HTTP/1.1 404 Not Found", Some("text/plain"), b"nope", &[]);
        let (exchange, _) = answer(&response, request("Echo")).await;
        assert_eq!(exchange.response.body.expect_err("failure envelope").code, Code::NotFound);
        assert!(exchange.is_reusable);
    });
}

#[test]
fn protocol_response_errors_become_protocol_codes() {
    future::block_on(async {
        let response = response_bytes("HTTP/1.1 200 OK", Some("text/plain"), b"hello", &[]);
        let (exchange, _) = answer(&response, request("Echo")).await;
        assert_eq!(exchange.response.body.expect_err("failure envelope").code, Code::Protocol);
        assert!(!exchange.is_reusable);

        let response = response_bytes("HTTP/1.1 200 OK", Some("application/apsa"), b"not an envelope", &[]);
        let (exchange, _) = answer(&response, request("Echo")).await;
        assert_eq!(exchange.response.body.expect_err("failure envelope").code, Code::Protocol);
        assert!(!exchange.is_reusable);

        let body = apsa_codec::to_vec(&Response::ok(Bytes::new()));
        let response = response_bytes("HTTP/1.1 200 OK", Some("application/apsa"), &body, &["x-apsa-version: 2"]);
        let (exchange, _) = answer(&response, request("Echo")).await;
        assert_eq!(exchange.response.body.expect_err("failure envelope").code, Code::Protocol);
    });
}

#[test]
fn connection_close_is_not_reusable() {
    future::block_on(async {
        let response = response_bytes(
            "HTTP/1.1 200 OK",
            Some("application/apsa"),
            &apsa_codec::to_vec(&Response::ok(Bytes::new())),
            &["connection: close"],
        );
        let (exchange, _) = answer(&response, request("Echo")).await;
        assert!(exchange.response.body.is_ok());
        assert!(!exchange.is_reusable);
    });
}

#[test]
fn server_errors_are_not_reusable() {
    future::block_on(async {
        let error = apsa_wire::WireErrorResponse::new(Code::Internal, "boom");
        let response = response_bytes(
            "HTTP/1.1 500 Internal Server Error",
            Some("application/apsa"),
            &apsa_codec::to_vec(&Response::error(error)),
            &[],
        );
        let (exchange, _) = answer(&response, request("Echo")).await;
        assert_eq!(exchange.response.body.expect_err("failure envelope").code, Code::Internal);
        assert!(!exchange.is_reusable);
    });
}

#[test]
fn http_body_bytes_equal_the_wire_encoding() {
    future::block_on(async {
        let mut request = request("Echo");
        request.body = Bytes::from_static(b"payload");
        let response = wire_response(&Response::ok(Bytes::new()));
        let (exchange, captured) = answer(&response, request.clone()).await;
        assert!(exchange.response.body.is_ok());

        let split = captured.windows(4).position(|window| window == b"\r\n\r\n").expect("head terminator") + 4;
        let (head, body) = captured.split_at(split);
        let head = std::str::from_utf8(head).expect("head is utf-8");
        assert!(head.starts_with("POST /notes.v1.Notes/Echo HTTP/1.1\r\n"), "{head}");
        assert!(head.contains(&format!("\r\ncontent-length: {}\r\n", body.len())));
        assert_eq!(body, apsa_codec::to_vec(&request).as_slice());
    });
}

#[test]
fn responses_without_a_length_are_rejected() {
    future::block_on(async {
        let response = b"HTTP/1.1 200 OK\r\ncontent-type: application/apsa\r\n\r\n".to_vec();
        let (client, mut server) = duplex();
        let cx = Ctx::new();
        let limits = limits();
        let exchanged = exchange(client, &cx, request("Echo"), &limits);
        let served = async {
            futures_lite::io::AsyncWriteExt::write_all(&mut server, &response).await.expect("write failed");
            drop(server);
        };
        let (exchanged, ()) = future::zip(exchanged, served).await;
        assert!(matches!(exchanged, Err(HttpError::MissingLength)));
    });
}

#[test]
fn invalid_requests_fail_before_the_wire() {
    future::block_on(async {
        let cx = Ctx::new();
        let mut envelope = request("Echo");
        envelope.service = "nodot".to_owned();
        let error = exchange(duplex().0, &cx, envelope, &limits()).await.expect_err("route is invalid");
        assert!(matches!(error, HttpError::InvalidRoute { .. }));

        let mut envelope = request("Echo");
        envelope.body = Bytes::from_static(b"0123456789");
        let limits = HttpLimits { max_message_bytes: 4, ..limits() };
        let error = exchange(duplex().0, &cx, envelope, &limits).await.expect_err("body is too large");
        assert!(matches!(error, HttpError::BodyTooLarge { .. }));
    });
}

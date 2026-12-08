mod support;

use std::sync::Arc;
use std::time::Duration;

use apsa_core::{Code, Shutdown};
use apsa_http::{HttpLimits, serve_connection};
use apsa_wire::Response;
use futures_lite::future;
use support::{
    base_headers, duplex, envelope, gateway, gateway_with, head_end, head_text, raw, raw_bytes, raw_with, request_line, status_line,
};

fn limits() -> HttpLimits {
    HttpLimits { idle_timeout_ms: 10, ..HttpLimits::default() }
}

#[expect(clippy::expect_used, reason = "test fixture envelope")]
fn decode_body(response: &[u8]) -> Response {
    apsa_codec::from_slice(&response[head_end(response)..]).expect("body is a wire envelope")
}

#[expect(clippy::panic, reason = "test fixture expects an error envelope")]
fn error_code(response: &[u8]) -> Code {
    match decode_body(response).body {
        Err(error) => error.code,
        Ok(_) => panic!("expected an error envelope"),
    }
}

#[test]
fn valid_request_reaches_the_service() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &base_headers(body.len()), &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 200 OK");
        let head = head_text(&response);
        assert!(head.contains("\r\ncontent-type: application/apsa\r\n"), "{head}");
        assert!(head.contains("\r\nx-apsa-version: 1\r\n"), "{head}");
        assert!(head.contains("\r\nx-request-id: "), "{head}");
        assert!(decode_body(&response).body.is_ok());
    });
}

#[test]
fn query_string_is_ignored() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo?trace=1"), &base_headers(body.len()), &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 200 OK");
    });
}

#[test]
fn other_headers_are_accepted_and_dropped() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let mut headers = base_headers(body.len());
        headers.push(("user-agent", "curl/8".to_owned()));
        headers.push(("cookie", "a=b".to_owned()));
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 200 OK");
    });
}

#[test]
fn wrong_method_is_rejected() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let response = raw(&gateway, raw_bytes("GET /notes.v1.Notes/Echo HTTP/1.1", &base_headers(body.len()), &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 405 Method Not Allowed");
        assert!(head_text(&response).contains("\r\nallow: POST\r\n"));
        assert_eq!(error_code(&response), Code::Unimplemented);
    });
}

#[test]
fn http_1_0_is_rejected() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let response = raw(&gateway, raw_bytes("POST /notes.v1.Notes/Echo HTTP/1.0", &base_headers(body.len()), &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 505 HTTP Version Not Supported");
    });
}

#[test]
fn media_type_and_accept_are_required() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let cases: [(&str, Option<&str>); 3] =
            [("content-type", None), ("content-type", Some("application/json")), ("accept", Some("text/html"))];
        for (name, value) in cases {
            let mut headers = base_headers(body.len());
            headers.retain(|(header, _)| *header != name);
            if let Some(value) = value {
                headers.push((name, value.to_owned()));
            }
            let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
            assert_eq!(status_line(&response), "HTTP/1.1 415 Unsupported Media Type", "{name} {value:?}");
        }
    });
}

#[test]
fn protocol_version_is_checked() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let mut headers = base_headers(body.len());
        headers.retain(|(name, _)| *name != "x-apsa-version");
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 200 OK");

        for version in ["0", "2", "01", "garbage"] {
            let mut headers = base_headers(body.len());
            headers.push(("x-apsa-version", version.to_owned()));
            let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
            assert_eq!(status_line(&response), "HTTP/1.1 415 Unsupported Media Type", "{version}");
        }
    });
}

#[test]
fn host_is_required() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let mut headers = base_headers(body.len());
        headers.retain(|(name, _)| *name != "host");
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 400 Bad Request");
    });
}

#[test]
fn length_is_required_and_unique() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let mut headers = base_headers(body.len());
        headers.retain(|(name, _)| *name != "content-length");
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 411 Length Required");

        let mut headers = base_headers(body.len());
        headers.push(("transfer-encoding", "chunked".to_owned()));
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 411 Length Required");

        let mut headers = base_headers(body.len());
        headers.retain(|(name, _)| *name != "content-length");
        headers.push(("content-length", body.len().to_string()));
        headers.push(("content-length", body.len().to_string()));
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 400 Bad Request");
    });
}

#[test]
fn expect_is_rejected() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let mut headers = base_headers(body.len());
        headers.push(("expect", "100-continue".to_owned()));
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 417 Expectation Failed");
    });
}

#[test]
fn invalid_routes_are_rejected() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        for target in ["/notes", "/notes.v1.Notes/", "/notes.v1.Notes/Echo/extra", "/Notes/Echo", "/notes.v1.Notes/ Echo"] {
            let response = raw(&gateway, raw_bytes(&request_line(target), &base_headers(body.len()), &body)).await;
            assert_eq!(status_line(&response), "HTTP/1.1 400 Bad Request", "{target}");
        }
    });
}

#[test]
fn envelope_must_agree_with_the_path() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Fail"), &base_headers(body.len()), &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 400 Bad Request");
        assert_eq!(error_code(&response), Code::Protocol);
    });
}

#[test]
fn invalid_metadata_is_rejected() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");

        let mut headers = base_headers(body.len());
        headers.push(("x-request-id", "not-a-uuid".to_owned()));
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 400 Bad Request");

        let mut headers = base_headers(body.len());
        headers.push(("x-apsa-", "orphan".to_owned()));
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 400 Bad Request");
    });
}

#[test]
fn malformed_head_is_rejected() {
    future::block_on(async {
        let gateway = gateway(limits());
        let response = raw(&gateway, b"this is not http\r\n\r\n".to_vec()).await;
        assert_eq!(status_line(&response), "HTTP/1.1 400 Bad Request");
        assert_eq!(error_code(&response), Code::Protocol);
    });
}

#[test]
fn head_limit_is_enforced() {
    future::block_on(async {
        let gateway = gateway(HttpLimits { max_head_bytes: 64, idle_timeout_ms: 10, ..HttpLimits::default() });
        let body = envelope("Echo");
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &base_headers(body.len()), &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 413 Payload Too Large");
    });
}

#[test]
fn body_limit_is_enforced() {
    future::block_on(async {
        let gateway = gateway(HttpLimits { max_message_bytes: 4, idle_timeout_ms: 10, ..HttpLimits::default() });
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &base_headers(5), b"hello")).await;
        assert_eq!(status_line(&response), "HTTP/1.1 413 Payload Too Large");
    });
}

#[test]
fn pipelined_requests_are_answered_in_order() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let mut bytes = raw_bytes(&request_line("/notes.v1.Notes/Echo"), &base_headers(body.len()), &body);
        let mut closing = base_headers(body.len());
        closing.push(("connection", "close".to_owned()));
        bytes.extend(raw_bytes(&request_line("/notes.v1.Notes/Echo"), &closing, &body));
        let response = raw(&gateway, bytes).await;
        let text = String::from_utf8_lossy(&response);
        assert_eq!(text.matches("HTTP/1.1 200 OK").count(), 2);
        assert!(text.contains("connection: close\r\n"));
    });
}

#[test]
fn connection_close_is_honoured() {
    future::block_on(async {
        let gateway = gateway(limits());
        let body = envelope("Echo");
        let mut headers = base_headers(body.len());
        headers.push(("connection", "close".to_owned()));
        let response = raw(&gateway, raw_bytes(&request_line("/notes.v1.Notes/Echo"), &headers, &body)).await;
        assert_eq!(status_line(&response), "HTTP/1.1 200 OK");
        assert!(head_text(&response).contains("\r\nconnection: close\r\n"));
    });
}

#[test]
fn idle_connection_is_closed() {
    future::block_on(async {
        let gateway = gateway(HttpLimits { idle_timeout_ms: 5, ..HttpLimits::default() });
        let (client, server) = duplex();
        let shutdown = Shutdown::new();
        let started = std::time::Instant::now();
        let (served, ()) = future::zip(serve_connection(server, &gateway, &shutdown), async {
            async_io::Timer::after(Duration::from_millis(5)).await;
        })
        .await;
        served.expect("idle close is not an error");
        assert!(started.elapsed() < Duration::from_millis(500));
        drop(client);
    });
}

#[test]
fn shutdown_finishes_the_in_flight_request() {
    future::block_on(async {
        let shutdown = Arc::new(Shutdown::new());
        let gateway = gateway_with(Arc::clone(&shutdown), limits());
        let body = envelope("Drain");
        let request = raw_bytes(&request_line("/notes.v1.Notes/Drain"), &base_headers(body.len()), &body);
        let response = raw_with(&gateway, &shutdown, request).await;
        assert_eq!(status_line(&response), "HTTP/1.1 200 OK");
        assert!(head_text(&response).contains("\r\nconnection: close\r\n"));
        let text = String::from_utf8_lossy(&response);
        assert_eq!(text.matches("HTTP/1.1 200 OK").count(), 1);
    });
}

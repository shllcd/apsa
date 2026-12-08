mod support;

use apsa_core::{Code, Ctx, HeaderName, HeaderValue, RpcError};
use apsa_http::{HttpGateway, HttpLimits, Status};
use apsa_wire::Request;
use bytes::Bytes;
use futures_lite::future;
use support::{base_headers, call, gateway, head_text, raw, raw_bytes, request, request_line, status_line};

fn limits() -> HttpLimits {
    HttpLimits { idle_timeout_ms: 10, ..HttpLimits::default() }
}

async fn send(gateway: &HttpGateway, request: &Request, extra: &[(&str, String)]) -> Vec<u8> {
    let body = apsa_codec::to_vec(request);
    let mut headers = base_headers(body.len());
    headers.extend(extra.iter().cloned());
    let target = format!("/{}/{}", request.service, request.method);
    raw(gateway, raw_bytes(&request_line(&target), &headers, &body)).await
}

#[expect(clippy::expect_used, reason = "test fixture header")]
fn header(name: &str, value: &str) -> (HeaderName, HeaderValue) {
    (HeaderName::parse(name).expect("valid name"), HeaderValue::parse(value).expect("valid value"))
}

#[test]
fn projected_headers_win_over_envelope_metadata() {
    future::block_on(async {
        let gateway = gateway(limits());
        let mut envelope = request("Echo");
        let (name, value) = header("tenant", "envelope");
        envelope.headers.insert(name, value);
        let (name, value) = header("authorization", "Bearer token");
        envelope.headers.insert(name, value);
        let extra = [("x-apsa-tenant", "proxy".to_owned()), ("authorization", "Bearer proxy".to_owned())];
        let response = send(&gateway, &envelope, &extra).await;
        assert_eq!(status_line(&response), "HTTP/1.1 200 OK");
        let head = head_text(&response);
        assert!(head.contains("\r\nx-apsa-tenant: proxy\r\n"), "{head}");
        assert!(!head.contains("envelope"));
        assert!(head.contains("\r\nx-apsa-authorization: Bearer proxy\r\n"), "{head}");
    });
}

#[test]
fn head_request_id_wins_over_the_envelope() {
    future::block_on(async {
        let gateway = gateway(limits());
        let mut envelope = request("Echo");
        envelope.request_id = Some(uuid::Uuid::now_v7());
        let head_id = uuid::Uuid::now_v7();
        let response = send(&gateway, &envelope, &[("x-request-id", head_id.to_string())]).await;
        let head = head_text(&response);
        assert!(head.contains(&format!("\r\nx-request-id: {head_id}\r\n")), "{head}");
    });
}

#[test]
fn request_id_is_generated_when_absent() {
    future::block_on(async {
        let gateway = gateway(limits());
        let response = send(&gateway, &request("Echo"), &[]).await;
        let head = head_text(&response);
        let line = head.lines().find_map(|line| line.strip_prefix("x-request-id: ")).expect("response carries a request id");
        uuid::Uuid::parse_str(line).expect("generated id is a uuid");
    });
}

#[test]
fn every_code_maps_to_a_status() {
    future::block_on(async {
        let gateway = gateway(limits());
        let cases = [
            (Code::InvalidArgument, Status::BAD_REQUEST),
            (Code::Unauthenticated, Status::UNAUTHORIZED),
            (Code::PermissionDenied, Status::FORBIDDEN),
            (Code::NotFound, Status::NOT_FOUND),
            (Code::AlreadyExists, Status::CONFLICT),
            (Code::ResourceExhausted, Status::TOO_MANY_REQUESTS),
            (Code::UnsupportedFormat, Status::UNSUPPORTED_MEDIA_TYPE),
            (Code::Protocol, Status::BAD_REQUEST),
            (Code::Internal, Status::INTERNAL_SERVER_ERROR),
            (Code::Unimplemented, Status::NOT_IMPLEMENTED),
            (Code::Unavailable, Status::SERVICE_UNAVAILABLE),
            (Code::DeadlineExceeded, Status::GATEWAY_TIMEOUT),
        ];
        for (code, status) in cases {
            let mut envelope = request("Fail");
            envelope.body = Bytes::from(vec![code.as_u8()]);
            let response = send(&gateway, &envelope, &[]).await;
            assert_eq!(status_line(&response), format!("HTTP/1.1 {} {}", status.as_u16(), status.reason()), "{code:?}");
        }
    });
}

#[test]
fn unknown_service_and_method_are_unimplemented() {
    future::block_on(async {
        let gateway = gateway(limits());
        let mut envelope = request("Echo");
        envelope.service = "other.v1.Other".to_owned();
        let response = send(&gateway, &envelope, &[]).await;
        assert_eq!(status_line(&response), "HTTP/1.1 501 Not Implemented");

        let response = send(&gateway, &request("Nope"), &[]).await;
        assert_eq!(status_line(&response), "HTTP/1.1 501 Not Implemented");
    });
}

#[test]
fn deadline_is_enforced() {
    future::block_on(async {
        let gateway = gateway(limits());
        let mut envelope = request("Sleep");
        envelope.timeout_ms = Some(20);
        let response = send(&gateway, &envelope, &[]).await;
        assert_eq!(status_line(&response), "HTTP/1.1 504 Gateway Timeout");
    });
}

#[test]
fn retry_hint_and_detail_survive() {
    future::block_on(async {
        let gateway = gateway(limits());
        let mut envelope = request("Fail");
        envelope.body = Bytes::from(vec![Code::ResourceExhausted.as_u8()]);
        let response = send(&gateway, &envelope, &[]).await;
        assert_eq!(status_line(&response), "HTTP/1.1 429 Too Many Requests");
        let head = head_text(&response);
        assert!(head.contains("\r\nretry-after: 2\r\n"), "{head}");

        let mut envelope = request("Fail");
        envelope.body = Bytes::from(vec![Code::ResourceExhausted.as_u8()]);
        let exchange = call(&gateway, &Ctx::new(), envelope).await;
        let error = exchange.response.body.expect_err("failure envelope");
        assert_eq!(error.code, Code::ResourceExhausted);
        assert_eq!(error.retry_after_ms, Some(1500));
        assert_eq!(error.detail_type.as_deref(), Some("u32"));
        assert_eq!(RpcError::from(error).detail::<u32>(), Ok(7));
    });
}

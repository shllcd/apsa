use std::future::pending;

use apsa_core::{Code, Ctx, RpcError, deadline};
use apsa_wire::Response;
use bytes::Bytes;
use futures_lite::future::block_on;

fn ok() -> Result<Response, RpcError> {
    Ok(Response::ok(Bytes::from_static(b"done")))
}

#[test]
fn passes_the_call_through_without_a_deadline() {
    let response = block_on(deadline::within(&Ctx::new(), async { ok() })).unwrap();
    assert_eq!(response.body, Ok(Bytes::from_static(b"done")));
}

#[test]
fn keeps_inner_errors_while_the_deadline_remains() {
    let cx = Ctx::new().with_timeout_ms(60_000);
    let error = block_on(deadline::within(&cx, async { Err(RpcError::new(Code::NotFound, "gone")) })).unwrap_err();
    assert_eq!(error.code(), Code::NotFound);
}

#[test]
fn reports_an_already_expired_deadline_without_polling() {
    let cx = Ctx::new().with_timeout_ms(0);
    let error = block_on(deadline::within(&cx, pending::<Result<Response, RpcError>>())).unwrap_err();
    assert_eq!(error.code(), Code::DeadlineExceeded);
}

#[test]
fn reports_an_elapsed_deadline() {
    let cx = Ctx::new().with_timeout_ms(1);
    let error = block_on(deadline::within(&cx, pending::<Result<Response, RpcError>>())).unwrap_err();
    assert_eq!(error.code(), Code::DeadlineExceeded);
    assert!(!error.message().is_empty());
}

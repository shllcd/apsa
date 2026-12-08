mod support;

use apsa_core::{Code, Ctx, DynService, Layer, Service};
use bytes::Bytes;
use futures_lite::future::block_on;

use support::{Fail, Mirror, Sprinkle, Tag, body, request};

#[test]
fn erased_dispatch_forwards_request_and_response() -> Result<(), apsa_core::RpcError> {
    let mut req = request("mirror", "echo");
    req.body = Bytes::from_static(b"payload");

    let response = block_on(DynService::new(Mirror).call(&Ctx::new(), req))?;
    assert_eq!(body(response), "mirror|echo|payload|0");
    Ok(())
}

#[test]
fn layer_sees_and_enriches_the_context() -> Result<(), apsa_core::RpcError> {
    let service = Sprinkle.layer(DynService::new(Mirror));
    let response = block_on(service.call(&Ctx::new(), request("mirror", "echo")))?;
    assert_eq!(body(response), "mirror|echo||7");
    Ok(())
}

#[test]
fn layer_propagates_inner_errors() {
    let service = Tag("outer").layer(DynService::new(Fail));
    let result = block_on(service.call(&Ctx::new(), request("fail", "call")));
    assert!(matches!(result, Err(error) if error.code() == Code::NotFound && error.message() == "missing"));
}

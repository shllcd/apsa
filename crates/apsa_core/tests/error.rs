use std::error::Error;
use std::fmt;

use apsa_core::{CallError, Code, DetailError, RpcError};

#[derive(Debug, PartialEq, Eq)]
struct DomainError(&'static str);

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "domain: {}", self.0)
    }
}

impl Error for DomainError {}

#[test]
fn errors_keep_their_code() {
    assert_eq!(RpcError::from(apsa_wire::Error::InvalidHeaderName).code(), Code::InvalidArgument);
    assert_eq!(RpcError::from(apsa_wire::Error::FrameTooLarge { length_bytes: 10, max_frame_bytes: 5 }).code(), Code::ResourceExhausted);
    let codec = RpcError::from(apsa_codec::Error::Eof);
    assert_eq!(codec.code(), Code::Protocol);
    assert!(!codec.message().is_empty());
}

#[test]
fn retry_after_is_optional() {
    let error = RpcError::new(Code::Unavailable, "busy");
    assert_eq!(error.code(), Code::Unavailable);
    assert_eq!(error.message(), "busy");
    assert_eq!(error.retry_after_ms(), None);
    assert_eq!(error.clone().with_retry_after_ms(250).retry_after_ms(), Some(250));
    assert_eq!(error.retry_after_ms(), None);
}

#[test]
fn details_round_trip_and_reject_the_wrong_type() {
    let error = RpcError::new(Code::AlreadyExists, "duplicate").with_detail(&7u64);
    assert!(error.detail_type().is_some_and(|name| name.ends_with("u64")));
    assert!(error.detail_payload().is_some());
    assert_eq!(error.detail::<u64>(), Ok(7));
    assert!(matches!(error.detail::<String>(), Err(DetailError::TypeMismatch { .. })));
    assert!(matches!(RpcError::new(Code::Internal, "plain").detail::<u64>(), Err(DetailError::Missing)));
}

#[test]
fn call_error_maps_both_sides_and_exposes_its_source() {
    let domain = CallError::Domain(DomainError("bad"));
    assert_eq!(domain.domain(), Some(&DomainError("bad")));
    assert!(domain.rpc().is_none());
    assert_eq!(domain.to_string(), "domain: bad");
    assert_eq!(domain.source().map(ToString::to_string), Some("domain: bad".to_owned()));
    assert_eq!(domain.map_domain(|error| error.0.len()), CallError::Domain(3));
    assert_eq!(CallError::Domain(DomainError("bad")).into_domain(), Some(DomainError("bad")));
    assert_eq!(CallError::<DomainError>::Domain(DomainError("bad")).into_rpc(), None);

    let rpc = RpcError::new(Code::NotFound, "gone");
    let from_rpc: CallError<DomainError> = CallError::from(rpc.clone());
    assert_eq!(from_rpc.to_string(), rpc.to_string());
    assert_eq!(from_rpc.source().map(ToString::to_string), Some(rpc.to_string()));
    assert_eq!(CallError::<DomainError>::from(rpc.clone()).into_rpc(), Some(rpc));
    assert_eq!(CallError::<DomainError>::from(RpcError::new(Code::Internal, "x")).into_domain(), None);
}

#[test]
fn wire_errors_round_trip_every_field() {
    let error = RpcError::new(Code::ResourceExhausted, "slow down").with_retry_after_ms(750).with_detail(&42u32);
    let wire = error.to_wire();
    assert_eq!(wire.code, Code::ResourceExhausted);
    assert_eq!(wire.message, "slow down");
    assert_eq!(wire.retry_after_ms, Some(750));
    assert_eq!(RpcError::from(wire), error);
    assert_eq!(error.to_wire().detail_type.as_deref(), error.detail_type());

    let plain = RpcError::from(apsa_wire::WireErrorResponse::new(Code::NotFound, "gone"));
    assert_eq!(plain.code(), Code::NotFound);
    assert_eq!(plain.message(), "gone");
    assert_eq!(plain.retry_after_ms(), None);
    assert_eq!(plain.detail_type(), None);
    assert_eq!(plain.detail_payload(), None);
}

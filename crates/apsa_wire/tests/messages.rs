use apsa_codec::wire::{Reader, Writer};
use apsa_codec::{Decode, Encode, from_slice, to_vec};
use apsa_wire::{
    Code, Error, HeaderName, HeaderValue, MAX_DETAIL_TYPE_BYTES, Metadata, MetadataLimits, Request, Response, WireErrorResponse,
};
use bytes::Bytes;
use uuid::Uuid;

fn metadata(pairs: &[(&str, &str)]) -> Result<Metadata, Error> {
    let mut metadata = Metadata::new();
    for (name, value) in pairs {
        metadata.insert(HeaderName::parse(name)?, HeaderValue::parse(value)?);
    }
    Ok(metadata)
}

fn sample_request() -> Result<Request, Error> {
    Ok(Request {
        service: String::from("notes.v1.Notes"),
        method: String::from("Create"),
        method_id: Some(2),
        request_id: Some(Uuid::from_u128(7)),
        timeout_ms: Some(1000),
        headers: metadata(&[("tenant", "acme"), ("authorization", "Bearer token")])?,
        body: Bytes::from_static(b"payload"),
    })
}

#[test]
fn request_roundtrips() {
    let request = sample_request().unwrap();
    let bytes = to_vec(&request);
    let decoded: Request = from_slice(&bytes).unwrap();
    assert_eq!(decoded, request);
}

#[test]
fn request_uses_the_presence_mask() {
    let mut request = sample_request().unwrap();
    request.method_id = None;
    request.request_id = None;
    request.timeout_ms = None;
    let bytes = to_vec(&request);
    let (_, mask) = Reader::new(&bytes).frame().unwrap();
    assert_eq!(mask, 0);

    request.timeout_ms = Some(5);
    let bytes = to_vec(&request);
    let (_, mask) = Reader::new(&bytes).frame().unwrap();
    assert_eq!(mask, 0b100);

    request.method_id = Some(1);
    request.request_id = Some(Uuid::nil());
    let bytes = to_vec(&request);
    let (_, mask) = Reader::new(&bytes).frame().unwrap();
    assert_eq!(mask, 0b111);
}

#[test]
fn request_enforces_metadata_limits() {
    let request = sample_request().unwrap();
    let bytes = to_vec(&request);
    let limits = MetadataLimits { max_headers_count: 1, max_headers_bytes: 8192 };
    let mut r = Reader::new(&bytes);
    assert_eq!(Request::decode_from(&mut r, &limits), Err(Error::TooManyHeaders { count: 2, max_headers_count: 1 }));
}

#[test]
fn request_ignores_trailing_frame_bytes() {
    let mut w = Writer::new();
    w.frame(0, |w| {
        String::from("svc").encode(w);
        String::from("method").encode(w);
        Metadata::new().encode(w);
        Bytes::from_static(b"x").encode(w);
        w.byte(0xee);
    });
    let request = Request::decode_from(&mut Reader::new(w.as_slice()), &MetadataLimits::default()).unwrap();
    assert_eq!(request.service, "svc");
    assert_eq!(request.method, "method");
    assert_eq!(request.body, Bytes::from_static(b"x"));
}

#[test]
fn response_ok_roundtrips() -> Result<(), Error> {
    let response = Response { headers: metadata(&[("tenant", "acme")])?, body: Ok(Bytes::from_static(b"result")) };
    let bytes = to_vec(&response);
    let decoded: Response = from_slice(&bytes).unwrap();
    assert_eq!(decoded, response);
    Ok(())
}

#[test]
fn response_error_roundtrips() -> Result<(), Error> {
    let error = WireErrorResponse {
        code: Code::NotFound,
        message: String::from("gone"),
        retry_after_ms: Some(500),
        detail_type: Some(String::from("notes.v1.NoteError")),
        detail_payload: Some(Bytes::from_static(b"detail")),
    };
    let response = Response { headers: metadata(&[("tenant", "acme")])?, body: Err(error) };
    let bytes = to_vec(&response);
    let decoded: Response = from_slice(&bytes).unwrap();
    assert_eq!(decoded, response);
    Ok(())
}

#[test]
fn response_constructors_start_with_empty_headers() {
    let response = Response::ok(Bytes::from_static(b"x"));
    assert!(response.headers.is_empty());
    let response = Response::error(WireErrorResponse::new(Code::Internal, "boom"));
    assert!(response.headers.is_empty());
}

#[test]
fn response_rejects_unknown_tags() {
    let mut w = Writer::new();
    w.frame(0, |w| {
        Metadata::new().encode(w);
        w.byte(9);
    });
    assert_eq!(Response::decode_from(&mut Reader::new(w.as_slice()), &MetadataLimits::default()), Err(Error::InvalidResponseTag(9)));
}

#[test]
fn detail_type_is_bounded() {
    let detail_type = "x".repeat(MAX_DETAIL_TYPE_BYTES + 1);
    let mut w = Writer::new();
    w.frame(0b10, |w| {
        Code::Internal.encode(w);
        String::from("message").encode(w);
        detail_type.encode(w);
    });
    assert_eq!(
        WireErrorResponse::decode_from(&mut Reader::new(w.as_slice())),
        Err(Error::DetailTypeTooLong { len_bytes: MAX_DETAIL_TYPE_BYTES + 1, max_bytes: MAX_DETAIL_TYPE_BYTES })
    );
}

#[test]
fn unknown_codes_map_to_internal() {
    assert_eq!(Code::from_u8(99), Code::Internal);
    assert_eq!(Code::decode(&mut Reader::new(&[99])), Ok(Code::Internal));
    assert_eq!(Code::from_u8(Code::NotFound.as_u8()), Code::NotFound);
}

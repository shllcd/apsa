use apsa_wire::{
    Code, Error, FrameHeader, HEADER_BYTES, Kind, PREFIX_BYTES, PROTOCOL_VERSION, decode_frame, decode_frame_header, decode_length_prefix,
    encode_frame, encode_frame_into,
};

const LIMIT_BYTES: usize = 1024;

#[test]
fn encodes_the_documented_header() {
    let bytes = encode_frame(Kind::Request, 0x0102_0304_0506_0708, b"hi", LIMIT_BYTES).unwrap();
    assert_eq!(&bytes[..PREFIX_BYTES], &[0, 0, 0, 12]);
    assert_eq!(bytes[4], PROTOCOL_VERSION);
    assert_eq!(bytes[5], 0);
    assert_eq!(&bytes[6..14], &[1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(&bytes[14..], b"hi");
}

#[test]
fn roundtrips_a_frame() {
    let bytes = encode_frame(Kind::Response, 7, b"body", LIMIT_BYTES).unwrap();
    let (frame, consumed) = decode_frame(&bytes, LIMIT_BYTES).unwrap();
    assert_eq!(frame.kind, Kind::Response);
    assert_eq!(frame.call_id, 7);
    assert_eq!(frame.body, b"body");
    assert_eq!(consumed, bytes.len());
}

#[test]
fn decodes_a_pipelined_prefix() {
    let mut bytes = encode_frame(Kind::Request, 1, b"first", LIMIT_BYTES).unwrap();
    let first_len = bytes.len();
    bytes.extend_from_slice(&encode_frame(Kind::Request, 2, b"second", LIMIT_BYTES).unwrap());

    let (frame, consumed) = decode_frame(&bytes, LIMIT_BYTES).unwrap();
    assert_eq!(frame.body, b"first");
    assert_eq!(consumed, first_len);

    let (frame, _) = decode_frame(&bytes[consumed..], LIMIT_BYTES).unwrap();
    assert_eq!(frame.call_id, 2);
    assert_eq!(frame.body, b"second");
}

#[test]
fn roundtrips_an_empty_body() {
    let bytes = encode_frame(Kind::Request, 0, b"", LIMIT_BYTES).unwrap();
    assert_eq!(bytes.len(), PREFIX_BYTES + HEADER_BYTES);
    let (frame, consumed) = decode_frame(&bytes, LIMIT_BYTES).unwrap();
    assert!(frame.body.is_empty());
    assert_eq!(consumed, bytes.len());
}

#[test]
fn appends_to_a_buffer() {
    let mut bytes = b"prefix".to_vec();
    encode_frame_into(Kind::Request, 3, b"x", LIMIT_BYTES, &mut bytes).unwrap();
    assert_eq!(&bytes[..6], b"prefix");
    let (frame, _) = decode_frame(&bytes[6..], LIMIT_BYTES).unwrap();
    assert_eq!(frame.call_id, 3);
    assert_eq!(frame.body, b"x");
}

#[test]
fn reports_the_header_of_an_unsupported_version() {
    let mut bytes = encode_frame(Kind::Request, 9, b"", LIMIT_BYTES).unwrap();
    bytes[4] = 2;
    let header = decode_frame_header(&bytes, LIMIT_BYTES).unwrap();
    assert_eq!(header.version, 2);
    assert_eq!(header.kind, Kind::Request);
    assert_eq!(header.call_id, 9);
    assert_eq!(decode_frame(&bytes, LIMIT_BYTES), Err(Error::UnsupportedVersion(2)));
}

#[test]
fn rejects_short_lengths() {
    let mut bytes = vec![0, 0, 0, 9];
    bytes.resize(PREFIX_BYTES + HEADER_BYTES, 0);
    assert_eq!(decode_frame_header(&bytes, LIMIT_BYTES), Err(Error::FrameTooShort { length_bytes: 9, header_bytes: HEADER_BYTES }));
}

#[test]
fn rejects_oversized_frames() {
    let bytes = encode_frame(Kind::Request, 0, b"hi", LIMIT_BYTES).unwrap();
    assert_eq!(decode_frame(&bytes, bytes.len() - 1), Err(Error::FrameTooLarge { length_bytes: 12, max_frame_bytes: bytes.len() - 1 }));
    assert_eq!(
        encode_frame(Kind::Request, 0, b"hi", bytes.len() - 1),
        Err(Error::FrameTooLarge { length_bytes: 12, max_frame_bytes: bytes.len() - 1 })
    );
}

#[test]
fn rejects_truncated_frames() {
    let bytes = encode_frame(Kind::Request, 0, b"hi", LIMIT_BYTES).unwrap();
    assert_eq!(decode_frame(&bytes[..PREFIX_BYTES], LIMIT_BYTES), Err(Error::Codec(apsa_codec::Error::Eof)));
    assert_eq!(decode_frame(&bytes[..PREFIX_BYTES + HEADER_BYTES], LIMIT_BYTES), Err(Error::Codec(apsa_codec::Error::Eof)));
}

#[test]
fn rejects_unknown_kinds() {
    let mut bytes = encode_frame(Kind::Request, 0, b"", LIMIT_BYTES).unwrap();
    bytes[5] = 2;
    assert_eq!(decode_frame_header(&bytes, LIMIT_BYTES), Err(Error::InvalidKind(2)));
}

#[test]
fn maps_errors_to_codes() {
    let cases = [
        (Error::FrameTooShort { length_bytes: 0, header_bytes: 10 }, Code::Protocol),
        (Error::FrameLengthOverflow { length_bytes: usize::MAX }, Code::Protocol),
        (Error::FrameTooLarge { length_bytes: 10, max_frame_bytes: 4 }, Code::ResourceExhausted),
        (Error::UnsupportedVersion(2), Code::UnsupportedFormat),
        (Error::InvalidKind(2), Code::Protocol),
        (Error::TooManyHeaders { count: 1, max_headers_count: 0 }, Code::ResourceExhausted),
        (Error::HeadersTooLarge { bytes: 1, max_headers_bytes: 0 }, Code::ResourceExhausted),
        (Error::InvalidHeaderName, Code::InvalidArgument),
        (Error::InvalidHeaderValue, Code::InvalidArgument),
        (Error::DetailTypeTooLong { len_bytes: 129, max_bytes: 128 }, Code::InvalidArgument),
        (Error::InvalidResponseTag(2), Code::Protocol),
        (Error::Codec(apsa_codec::Error::Eof), Code::Protocol),
    ];
    for (error, code) in cases {
        assert_eq!(error.code(), code, "{error}");
    }
}

#[test]
fn decodes_the_length_prefix_alone() {
    let bytes = encode_frame(Kind::Request, 0, b"body", LIMIT_BYTES).unwrap();
    let prefix: [u8; PREFIX_BYTES] = bytes[..PREFIX_BYTES].try_into().unwrap();
    assert_eq!(decode_length_prefix(&prefix, LIMIT_BYTES), Ok(HEADER_BYTES + 4));
    assert_eq!(
        decode_length_prefix(&prefix, PREFIX_BYTES + HEADER_BYTES + 3),
        Err(Error::FrameTooLarge { length_bytes: HEADER_BYTES + 4, max_frame_bytes: PREFIX_BYTES + HEADER_BYTES + 3 })
    );
    assert_eq!(decode_length_prefix(&[0, 0, 0, 9], LIMIT_BYTES), Err(Error::FrameTooShort { length_bytes: 9, header_bytes: HEADER_BYTES }));
}

#[test]
fn encodes_a_header_without_a_body() {
    let mut bytes = Vec::new();
    FrameHeader::new(Kind::Response, 42, 3, LIMIT_BYTES).unwrap().encode_into(&mut bytes).unwrap();
    assert_eq!(bytes.len(), PREFIX_BYTES + HEADER_BYTES);
    bytes.extend_from_slice(b"abc");
    let (frame, consumed) = decode_frame(&bytes, LIMIT_BYTES).unwrap();
    assert_eq!(frame.kind, Kind::Response);
    assert_eq!(frame.call_id, 42);
    assert_eq!(frame.body, b"abc");
    assert_eq!(consumed, bytes.len());
}

#[test]
fn rejects_headers_outside_the_limits() {
    let exact = PREFIX_BYTES + HEADER_BYTES;
    assert_eq!(
        FrameHeader::new(Kind::Request, 0, 0, exact),
        Ok(FrameHeader { version: PROTOCOL_VERSION, kind: Kind::Request, call_id: 0, length_bytes: HEADER_BYTES })
    );
    assert_eq!(
        FrameHeader::new(Kind::Request, 0, 1, exact),
        Err(Error::FrameTooLarge { length_bytes: HEADER_BYTES + 1, max_frame_bytes: exact })
    );
    assert_eq!(FrameHeader::new(Kind::Request, 0, usize::MAX, LIMIT_BYTES), Err(Error::FrameLengthOverflow { length_bytes: usize::MAX }));
}

use apsa_codec::{from_slice, to_vec};

#[test]
fn bytes_roundtrip() {
    let value = bytes::Bytes::from_static(b"apsa codec");
    let encoded = to_vec(&value);
    assert_eq!(from_slice::<bytes::Bytes>(&encoded).unwrap(), value);
    assert_eq!(encoded[0] as usize, value.len());
}

#[test]
fn uuid_roundtrip() {
    let value = uuid::Uuid::from_bytes([0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
    let encoded = to_vec(&value);
    assert_eq!(encoded.len(), 16);
    assert_eq!(encoded, value.as_bytes());
    assert_eq!(from_slice::<uuid::Uuid>(&encoded).unwrap(), value);
}

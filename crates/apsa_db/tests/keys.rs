use apsa_db::{CursorToken, KeyPart, encode_key};
use uuid::Uuid;

fn ordered(values: &[impl KeyPart]) -> Vec<Vec<u8>> {
    values.iter().map(encode_key).collect()
}

#[test]
fn unsigned_and_signed_order_match_their_values() {
    let unsigned = ordered(&[0u64, 1, 2, 255, 256, u64::MAX]);
    assert!(unsigned.windows(2).all(|pair| pair[0] < pair[1]));
    let signed = ordered(&[i64::MIN, -1000, -1, 0, 1, 1000, i64::MAX]);
    assert!(signed.windows(2).all(|pair| pair[0] < pair[1]));
    let sixteen = ordered(&[0u16, 1, 255, 256, u16::MAX]);
    assert!(sixteen.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn floats_use_total_order() {
    let floats = ordered(&[f64::NEG_INFINITY, -100.0, -1.0, -0.5, 0.0, 0.5, 1.0, 100.0, f64::INFINITY]);
    assert!(floats.windows(2).all(|pair| pair[0] < pair[1]));
    let single = ordered(&[f32::NEG_INFINITY, -1.0f32, 0.0, 1.0, f32::INFINITY]);
    assert!(single.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn escaped_strings_stay_prefix_free_and_ordered() {
    let values = ["", "\0", "a", "a\0", "a\0b", "aa", "b"];
    let encoded = ordered(&values);
    assert!(encoded.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(encoded.iter().all(|bytes| bytes.ends_with(&[0, 0])));
    let raw = ["a".to_owned(), "a\0b".to_owned()];
    assert!(ordered(&raw).windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn bytes_options_and_uuids_roundtrip_order() {
    let bytes = ordered(&[b"".as_slice(), b"\0".as_slice(), b"a".as_slice(), b"b".as_slice()]);
    assert!(bytes.windows(2).all(|pair| pair[0] < pair[1]));

    let options = ordered(&[Some(1u64), Some(2), Some(u64::MAX)]);
    assert!(options.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(encode_key(&Option::<u64>::None) < options[0]);

    let uuids = [Uuid::from_u128(0), Uuid::from_u128(1), Uuid::from_u128(u128::MAX)];
    let encoded = ordered(&uuids);
    assert!(encoded.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(encoded[0].len(), 16);
}

#[test]
fn composite_tuple_order_is_lexicographic() {
    let encoded = ordered(&[(1u64, 2u64), (1, 3), (2, 0)]);
    assert!(encoded.windows(2).all(|pair| pair[0] < pair[1]));
    let prefix = encode_key(&(1u64,));
    assert!(encoded[0].starts_with(&prefix));
    assert!(encoded[1].starts_with(&prefix));
    assert!(!encoded[2].starts_with(&prefix));
}

#[test]
fn strings_order_like_their_source_bytes() {
    let encoded = ordered(&["a", "ab", "abc", "b"]);
    assert!(encoded.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn cursor_tokens_roundtrip_and_reject_garbage() {
    let mut raw = Vec::new();
    raw.push(1u8);
    raw.extend_from_slice(&7u64.to_be_bytes());
    raw.push(1);
    raw.extend_from_slice(b"key");
    let encoded = apsa_db_encode(&raw);
    let token = CursorToken::parse(&encoded).expect("parse");
    assert_eq!(token.as_str(), encoded);
    assert!(CursorToken::parse("***").is_err());
    assert!(CursorToken::parse("").is_err());
}

fn apsa_db_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from);
        let b2 = chunk.get(2).copied().map(u32::from);
        let triple = (b0 << 16) | (b1.unwrap_or(0) << 8) | b2.unwrap_or(0);
        out.push(ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if b1.is_some() { ALPHABET[((triple >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if b2.is_some() { ALPHABET[(triple & 0x3F) as usize] as char } else { '=' });
    }
    out
}

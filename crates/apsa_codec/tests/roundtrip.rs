use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use apsa_codec::{
    Decode, Encode, Encoder, Error, SeqRef, Unknown, UnknownRef, encode_into, from_slice, from_slice_prefix, to_vec,
    to_vec_with_capacity_bytes,
};

fn roundtrip<T>(value: &T) -> Result<(), Error>
where
    T: Encode + for<'de> Decode<'de> + PartialEq + std::fmt::Debug,
{
    let bytes = to_vec(value);
    let decoded: T = from_slice(&bytes)?;
    assert_eq!(&decoded, value);
    Ok(())
}

#[test]
fn primitives_roundtrip() -> Result<(), Error> {
    roundtrip(&())?;
    roundtrip(&true)?;
    roundtrip(&false)?;
    roundtrip(&u8::MAX)?;
    roundtrip(&i8::MIN)?;
    roundtrip(&u16::MAX)?;
    roundtrip(&u32::MAX)?;
    roundtrip(&u64::MAX)?;
    roundtrip(&usize::MAX)?;
    roundtrip(&i16::MIN)?;
    roundtrip(&i32::MIN)?;
    roundtrip(&i64::MIN)?;
    roundtrip(&isize::MIN)?;
    roundtrip(&1.5f32)?;
    roundtrip(&f64::NEG_INFINITY)?;
    roundtrip(&String::from("apsa"))?;
    roundtrip(&vec![1u32, 2, 3])?;
    roundtrip(&vec![1u8, 2, 3])?;
    roundtrip(&VecDeque::from(vec![1u32, 2, 3]))?;
    roundtrip(&Some(7u32))?;
    roundtrip(&Option::<u32>::None)?;
    roundtrip(&(1u32, String::from("x"), true))?;
    roundtrip(&[1u32, 2, 3])?;
    roundtrip(&[1u8, 2, 3, 4])?;
    roundtrip(&BTreeMap::from([(1u32, String::from("a")), (2, String::from("b"))]))?;
    roundtrip(&BTreeSet::from([3u32, 1, 2]))?;
    roundtrip(&Box::new(9u32))?;
    roundtrip(&std::rc::Rc::new(String::from("rc")))?;
    roundtrip(&std::sync::Arc::new(vec![4u16, 5]))?;
    Ok(())
}

#[test]
fn borrowed_types_are_zero_copy() {
    let bytes = to_vec("borrowed");
    let (text, rest): (&str, &[u8]) = from_slice_prefix(&bytes).unwrap();
    assert_eq!(text, "borrowed");
    assert!(rest.is_empty());
    assert!(bytes.as_ptr_range().contains(&text.as_ptr()));

    let bytes = to_vec(&vec![1u32, 2, 3, 4]);
    let seq: SeqRef<'_, u32> = from_slice(&bytes).unwrap();
    assert_eq!(seq.len(), 4);
    assert!(!seq.is_empty());
    assert!(bytes.as_ptr_range().contains(&seq.as_bytes().as_ptr()));
    assert_eq!(seq.iter().collect::<Vec<_>>(), vec![1, 2, 3, 4]);
    assert_eq!(seq.into_iter().map(|item| item * 2).collect::<Vec<_>>(), vec![2, 4, 6, 8]);
    assert_eq!(to_vec(&seq), bytes);
}

#[test]
fn empty_sequence_borrows_nothing() {
    let bytes = to_vec(&Vec::<u32>::new());
    let seq: SeqRef<'_, u32> = from_slice(&bytes).unwrap();
    assert!(seq.is_empty());
    assert_eq!(seq.len(), 0);
    assert_eq!(seq.iter().count(), 0);
}

#[test]
fn seq_ref_validates_truncated_items() {
    let bytes = [3u8, 0x80, 0x80, 0x80];
    let error = from_slice::<SeqRef<'_, u32>>(&bytes).unwrap_err();
    assert_eq!(error, Error::Eof);
}

#[test]
fn encoder_appends_and_clears() {
    let mut encoder = Encoder::with_capacity_bytes(8);
    let first = encoder.encode(&1u32).to_vec();
    let both = encoder.encode(&2u32).to_vec();
    assert_eq!(first, to_vec(&1u32));
    assert_eq!(both.len(), 2);
    encoder.clear();
    assert_eq!(encoder.into_vec(), Vec::new());
}

#[test]
fn encode_into_reuses_the_buffer() {
    let mut buffer = to_vec(&1u32);
    let capacity = buffer.capacity();
    encode_into(&2u32, &mut buffer);
    assert_eq!(buffer.len(), 2);
    assert!(buffer.capacity() >= capacity);
    assert_eq!(&buffer[..], [1, 2]);
}

#[test]
fn to_vec_with_capacity_reserves_room() {
    let bytes = to_vec_with_capacity_bytes(&"apsa", 64);
    assert!(bytes.capacity() >= 64);
    assert_eq!(bytes, to_vec(&"apsa"));
}

#[test]
fn from_slice_reports_trailing_bytes() {
    let mut bytes = to_vec(&1u32);
    bytes.extend_from_slice(&[0, 0]);
    assert_eq!(from_slice::<u32>(&bytes), Err(Error::TrailingBytes { remaining_bytes: 2 }));
}

#[test]
fn invalid_bool_is_rejected() {
    assert_eq!(from_slice::<bool>(&[2]), Err(Error::InvalidBool(2)));
}

#[test]
fn invalid_utf8_is_rejected() {
    assert_eq!(from_slice::<String>(&[1, 0xff]), Err(Error::InvalidUtf8));
}

mod reexport {
    pub use apsa_codec::*;
}

#[derive(Debug, PartialEq, Encode, Decode)]
#[codec(crate = "crate::reexport")]
#[codec(transparent)]
struct Reexported {
    value: u32,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Named {
    id: u64,
    name: String,
    next: Option<u32>,
    later: Option<u8>,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Tuple(u32, String);

#[derive(Debug, PartialEq, Encode, Decode)]
struct Unit;

#[derive(Debug, PartialEq, Encode, Decode)]
#[codec(transparent)]
struct Id(u64);

#[derive(Debug, PartialEq, Encode, Decode)]
#[codec(transparent)]
struct Wrapped {
    value: u32,
}

#[test]
fn derived_structs_roundtrip() -> Result<(), Error> {
    roundtrip(&Named { id: 1, name: String::from("a"), next: Some(2), later: None })?;
    roundtrip(&Named { id: 3, name: String::new(), next: None, later: Some(9) })?;
    roundtrip(&Tuple(4, String::from("t")))?;
    roundtrip(&Unit)?;
    Ok(())
}

#[test]
fn crate_path_can_be_overridden() {
    roundtrip(&Reexported { value: 3 }).unwrap();
    assert_eq!(to_vec(&Reexported { value: 3 }), to_vec(&3u32));
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Nested {
    inner: Named,
    tail: Vec<u8>,
}

#[test]
fn nested_frames_roundtrip() -> Result<(), Error> {
    roundtrip(&Nested { inner: Named { id: 1, name: String::from("nested"), next: Some(2), later: None }, tail: vec![7; 300] })
}

#[test]
fn transparent_structs_match_their_inner_value() {
    assert_eq!(to_vec(&Id(9)), to_vec(&9u64));
    assert_eq!(to_vec(&Wrapped { value: 9 }), to_vec(&9u32));
}

#[test]
fn optional_fields_use_the_presence_mask() {
    let bytes = to_vec(&Named { id: 1, name: String::new(), next: None, later: Some(1) });
    let mask = bytes[1];
    assert_eq!(mask, 0b10);
}

#[test]
fn borrowed_cows_roundtrip() {
    let cow = Cow::<str>::Owned(String::from("cow"));
    let bytes = to_vec(&cow);
    let decoded: Cow<'_, str> = from_slice(&bytes).unwrap();
    assert_eq!(decoded, cow);

    let cow = Cow::<[u8]>::Owned(vec![1, 2, 3]);
    let bytes = to_vec(&cow);
    let decoded: Cow<'_, [u8]> = from_slice(&bytes).unwrap();
    assert_eq!(decoded, cow);
}

#[test]
fn omitted_optional_fields_stay_absent() {
    #[derive(Debug, PartialEq, Encode, Decode)]
    struct Older {
        id: u64,
        name: String,
    }

    let older = Older { id: 1, name: String::from("a") };
    let decoded: Named = from_slice(&to_vec(&older)).unwrap();
    assert_eq!(decoded, Named { id: 1, name: String::from("a"), next: None, later: None });
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct WithDefault {
    id: u32,
    #[codec(default)]
    score: u64,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct IdOnly {
    id: u32,
}

#[test]
fn default_field_fills_an_absent_tail() {
    let decoded: WithDefault = from_slice(&to_vec(&IdOnly { id: 7 })).unwrap();
    assert_eq!(decoded, WithDefault { id: 7, score: 0 });
}

mod hex_byte {
    use apsa_codec::{Error, wire};

    pub fn encode(value: &u8, w: &mut wire::Writer) {
        w.bytes(format!("{value:02x}").as_bytes());
    }

    pub fn decode(r: &mut wire::Reader<'_>) -> Result<u8, Error> {
        let pair = r.take(2)?;
        u8::from_str_radix(core::str::from_utf8(pair).map_err(|_| Error::InvalidUtf8)?, 16).map_err(|_| Error::Custom("hex"))
    }
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Custom {
    #[codec(with = "hex_byte")]
    byte: u8,
}

#[derive(Debug, PartialEq, Encode, Decode)]
#[codec(transparent)]
struct CustomNewtype(#[codec(with = "hex_byte")] u8);

#[test]
fn custom_codecs_are_used() -> Result<(), Error> {
    assert_eq!(to_vec(&Custom { byte: 0x0a }), vec![4, b'0', b'a']);
    assert_eq!(to_vec(&CustomNewtype(0xff)), vec![b'f', b'f']);
    roundtrip(&Custom { byte: 0x42 })?;
    roundtrip(&CustomNewtype(0x42))?;
    Ok(())
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Skipped {
    a: u32,
    #[codec(skip)]
    b: String,
}

#[test]
fn skipped_fields_stay_off_the_wire() {
    let value = Skipped { a: 1, b: String::from("ignored") };
    let decoded: Skipped = from_slice(&to_vec(&value)).unwrap();
    assert_eq!(decoded, Skipped { a: 1, b: String::new() });
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum Kind {
    Unit,
    Newtype(u32),
    Fields { a: u8, b: Option<u16> },
}

#[test]
fn derived_enums_roundtrip() -> Result<(), Error> {
    roundtrip(&Kind::Unit)?;
    roundtrip(&Kind::Newtype(7))?;
    roundtrip(&Kind::Fields { a: 1, b: Some(2) })?;
    roundtrip(&Kind::Fields { a: 1, b: None })?;
    Ok(())
}

#[derive(Debug, PartialEq, Encode, Decode)]
#[repr(u32)]
enum WithIndexes {
    A = 5,
    B(u32),
    C,
}

#[test]
fn explicit_discriminants_set_variant_indexes() -> Result<(), Error> {
    assert_eq!(to_vec(&WithIndexes::A), vec![10]);
    assert_eq!(to_vec(&WithIndexes::B(1)), vec![13, 2, 1]);
    assert_eq!(to_vec(&WithIndexes::C), vec![14]);
    roundtrip(&WithIndexes::B(1))?;
    roundtrip(&WithIndexes::C)?;
    Ok(())
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum WithOther {
    Known,
    #[codec(other)]
    Other(u32),
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum WithOtherUnit {
    Known,
    #[codec(other)]
    Other,
}

#[test]
fn unknown_variant_maps_to_other() {
    let bytes = [15, 2, 42];
    assert_eq!(from_slice::<WithOther>(&bytes), Ok(WithOther::Other(7)));
    assert_eq!(from_slice::<WithOtherUnit>(&bytes), Ok(WithOtherUnit::Other));
    assert_eq!(from_slice::<WithOtherUnit>(&to_vec(&WithOtherUnit::Known)), Ok(WithOtherUnit::Known));
}

#[test]
fn other_variant_encoding_loses_unknown_payload() {
    let decoded: WithOther = from_slice(&[15, 2, 42]).unwrap();
    assert_eq!(to_vec(&decoded), vec![14]);
}

#[test]
fn unknown_variant_without_other_is_an_error() {
    assert_eq!(from_slice::<Kind>(&[20]), Err(Error::UnknownVariant { ty: "Kind", index: 10 }));
}

#[test]
fn unit_variant_with_payload_is_an_error() {
    assert_eq!(from_slice::<Kind>(&[1, 0]), Err(Error::UnexpectedPayload { ty: "Kind", index: 0 }));
}

#[test]
fn payload_variant_without_frame_is_an_error() {
    assert_eq!(from_slice::<Kind>(&[2]), Err(Error::MissingPayload { ty: "Kind", index: 1 }));
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Newer {
    a: u32,
    c: Option<u8>,
    d: String,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct UnknownTail {
    a: u32,
    #[codec(unknown)]
    rest: Unknown,
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct UnknownTailRef<'a> {
    a: u32,
    #[codec(unknown)]
    rest: UnknownRef<'a>,
}

#[test]
fn unknown_field_preserves_newer_data() {
    let newer = Newer { a: 1, c: Some(9), d: String::from("later") };
    let bytes = to_vec(&newer);

    let decoded: UnknownTail = from_slice(&bytes).unwrap();
    assert_eq!(decoded.a, 1);
    assert!(!decoded.rest.is_empty());
    assert_eq!(to_vec(&decoded), bytes);

    let borrowed: UnknownTailRef<'_> = from_slice(&bytes).unwrap();
    assert_eq!(borrowed.a, 1);
    assert_eq!(borrowed.rest.to_owned(), decoded.rest);
    assert_eq!(to_vec(&borrowed), bytes);
}

#[test]
fn older_reader_ignores_trailing_frame_data() {
    #[derive(Debug, PartialEq, Encode, Decode)]
    struct Older {
        a: u32,
    }

    let decoded: Older = from_slice(&to_vec(&Newer { a: 1, c: Some(9), d: String::from("later") })).unwrap();
    assert_eq!(decoded, Older { a: 1 });
}

#[derive(Debug, PartialEq, Encode, Decode)]
enum GenericOther<T> {
    Value(T),
    #[codec(other)]
    Other(u16),
}

#[test]
fn generic_enums_roundtrip() -> Result<(), Error> {
    roundtrip(&GenericOther::Value(1u32))?;
    roundtrip(&GenericOther::<u32>::Other(9))?;
    Ok(())
}

#[derive(Debug, PartialEq, Encode, Decode)]
struct Borrowing<'a> {
    text: &'a str,
    bytes: &'a [u8],
}

#[test]
fn borrowed_fields_are_zero_copy() {
    let owned = Borrowing { text: "apsa", bytes: b"codec" };
    let bytes = to_vec(&owned);
    let decoded: Borrowing<'_> = from_slice(&bytes).unwrap();
    assert_eq!(decoded, owned);
    assert!(bytes.as_ptr_range().contains(&decoded.text.as_ptr()));
}

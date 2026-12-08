use apsa_codec::to_vec;
use apsa_codec::wire::Reader;
use apsa_wire::{Error, HeaderName, HeaderValue, MAX_HEADER_NAME_BYTES, MAX_HEADER_VALUE_BYTES, Metadata, MetadataLimits};

fn name(raw: &str) -> Result<HeaderName, Error> {
    HeaderName::parse(raw)
}

fn value(raw: &str) -> Result<HeaderValue, Error> {
    HeaderValue::parse(raw)
}

#[test]
fn parses_header_names() -> Result<(), Error> {
    assert_eq!(name("tenant")?.as_str(), "tenant");
    assert_eq!(name("x-request-id")?.as_str(), "x-request-id");
    assert_eq!(name("a_b-0")?.as_str(), "a_b-0");
    assert_eq!(name(&"a".repeat(MAX_HEADER_NAME_BYTES))?.as_str().len(), MAX_HEADER_NAME_BYTES);
    assert_eq!(HeaderName::parse(""), Err(Error::InvalidHeaderName));
    assert_eq!(HeaderName::parse("Tenant"), Err(Error::InvalidHeaderName));
    assert_eq!(HeaderName::parse("tenant "), Err(Error::InvalidHeaderName));
    assert_eq!(HeaderName::parse(&"a".repeat(MAX_HEADER_NAME_BYTES + 1)), Err(Error::InvalidHeaderName));
    Ok(())
}

#[test]
fn parses_header_values() -> Result<(), Error> {
    assert_eq!(value("")?.as_str(), "");
    assert_eq!(value("hello world")?.as_str(), "hello world");
    assert_eq!(value(&"a".repeat(MAX_HEADER_VALUE_BYTES))?.as_str().len(), MAX_HEADER_VALUE_BYTES);
    assert_eq!(HeaderValue::parse("a\nb"), Err(Error::InvalidHeaderValue));
    assert_eq!(HeaderValue::parse("a\u{7f}b"), Err(Error::InvalidHeaderValue));
    assert_eq!(HeaderValue::parse(&"a".repeat(MAX_HEADER_VALUE_BYTES + 1)), Err(Error::InvalidHeaderValue));
    Ok(())
}

#[test]
fn metadata_roundtrips_in_sorted_order() -> Result<(), Error> {
    let mut metadata = Metadata::new();
    metadata.insert(name("zulu")?, value("last")?);
    metadata.insert(name("alpha")?, value("first")?);

    let bytes = to_vec(&metadata);
    let decoded: Metadata = apsa_codec::from_slice(&bytes).unwrap();
    assert_eq!(decoded, metadata);
    let keys: Vec<&str> = decoded.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(keys, ["alpha", "zulu"]);
    Ok(())
}

#[test]
fn duplicate_names_keep_the_last_value() -> Result<(), Error> {
    let bytes = to_vec(&vec![("tenant", "first"), ("tenant", "last")]);
    let decoded: Metadata = apsa_codec::from_slice(&bytes).unwrap();
    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded.get(&name("tenant")?), Some(&value("last")?));
    Ok(())
}

#[test]
fn overwrites_existing_entries() -> Result<(), Error> {
    let mut metadata = Metadata::new();
    metadata.insert(name("tenant")?, value("first")?);
    assert_eq!(metadata.insert(name("tenant")?, value("last")?), Some(value("first")?));
    assert_eq!(metadata.get(&name("tenant")?), Some(&value("last")?));
    Ok(())
}

#[test]
fn enforces_count_limits() -> Result<(), Error> {
    let mut metadata = Metadata::new();
    for index in 0..3 {
        metadata.insert(HeaderName::parse(&format!("h{index}"))?, value("v")?);
    }
    let bytes = to_vec(&metadata);
    let mut r = Reader::new(&bytes);
    let limits = MetadataLimits { max_headers_count: 2, max_headers_bytes: 8192 };
    assert_eq!(Metadata::decode_with(&mut r, &limits), Err(Error::TooManyHeaders { count: 3, max_headers_count: 2 }));
    Ok(())
}

#[test]
fn enforces_byte_limits() -> Result<(), Error> {
    let mut metadata = Metadata::new();
    metadata.insert(name("tenant")?, value("0123456789")?);
    let bytes = to_vec(&metadata);
    let mut r = Reader::new(&bytes);
    let limits = MetadataLimits { max_headers_count: 64, max_headers_bytes: 4 };
    match Metadata::decode_with(&mut r, &limits) {
        Err(Error::HeadersTooLarge { max_headers_bytes, .. }) => assert_eq!(max_headers_bytes, 4),
        other => panic!("unexpected {other:?}"),
    }
    Ok(())
}

#[test]
fn rejects_invalid_header_names_from_the_wire() {
    let bytes = to_vec(&vec![("Tenant", "value")]);
    let mut r = Reader::new(&bytes);
    assert_eq!(Metadata::decode_with(&mut r, &MetadataLimits::default()), Err(Error::InvalidHeaderName));
}

#[test]
fn rejects_invalid_header_values_from_the_wire() {
    let bytes = to_vec(&vec![("tenant", "a\nb")]);
    let mut r = Reader::new(&bytes);
    assert_eq!(Metadata::decode_with(&mut r, &MetadataLimits::default()), Err(Error::InvalidHeaderValue));
}

use apsa_codec::Error;
use apsa_codec::wire::{Reader, Writer};

fn varint_roundtrip(value: u64) {
    let mut w = Writer::new();
    w.varint(value);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.varint(), Ok(value));
    assert!(r.is_empty());
}

#[test]
fn varint_roundtrips_at_boundaries() {
    for value in [0, 1, 0x7f, 0x80, 0x3fff, 0x4000, 0x1f_ffff, 0x20_0000, u64::MAX / 2, u64::MAX - 1, u64::MAX] {
        varint_roundtrip(value);
    }
}

#[test]
fn varint_writes_minimal_form() {
    let cases: &[(u64, &[u8])] = &[
        (0, &[0x00]),
        (0x7f, &[0x7f]),
        (0x80, &[0x80, 0x01]),
        (0x3fff, &[0xff, 0x7f]),
        (0x4000, &[0x80, 0x80, 0x01]),
        (u64::MAX, &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01]),
    ];
    for (value, expected) in cases {
        let mut w = Writer::new();
        w.varint(*value);
        assert_eq!(w.as_slice(), *expected, "value {value}");
    }
}

#[test]
fn varint_roundtrips_dense_values() {
    for value in (0..100_000).step_by(7).chain([1 << 20, 1 << 35, 1 << 55, 1 << 56, 1 << 63]) {
        varint_roundtrip(value);
    }
}

#[test]
fn varint_accepts_non_minimal_form() {
    let mut r = Reader::new(&[0x80, 0x00]);
    assert_eq!(r.varint(), Ok(0));
}

#[test]
fn varint_rejects_overflow() {
    let mut r = Reader::new(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02]);
    assert_eq!(r.varint(), Err(Error::VarintOverflow));

    let mut r = Reader::new(&[0x80; 11]);
    assert_eq!(r.varint(), Err(Error::VarintOverflow));
}

#[test]
fn varint_reports_eof_mid_value() {
    let mut r = Reader::new(&[0x80]);
    assert_eq!(r.varint(), Err(Error::Eof));
}

#[test]
fn zigzag_roundtrips() {
    for value in [0, -1, 1, -2, i64::MIN, i64::MAX, -1_000_000, 1_000_000] {
        let mut w = Writer::new();
        w.zigzag(value);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        assert_eq!(r.zigzag(), Ok(value));
    }
}

#[test]
fn zigzag_maps_small_values_to_one_byte() {
    for value in [-64, -1, 0, 63] {
        let mut w = Writer::new();
        w.zigzag(value);
        assert_eq!(w.as_slice().len(), 1);
    }
}

#[test]
fn frame_keeps_small_bodies_in_place() {
    for len in [0usize, 1, 31, 62, 63] {
        let mut w = Writer::new();
        w.frame(0, |w| w.bytes(&vec![0xab; len]));
        let bytes = w.into_vec();
        assert_eq!(bytes.len(), len + 1);
        assert_eq!(bytes[0], (len as u8) << 1);
        assert!(bytes[1..].iter().all(|byte| *byte == 0xab));

        let mut r = Reader::new(&bytes);
        let (body, mask) = r.frame().unwrap();
        assert_eq!(mask, 0);
        assert_eq!(body.as_slice(), &bytes[1..]);
        assert!(r.is_empty());
    }
}

#[test]
fn frame_widens_large_bodies() {
    let len = 1000usize;
    let mut w = Writer::new();
    w.frame(0, |w| w.bytes(&vec![0x5a; len]));
    let bytes = w.into_vec();

    let mut r = Reader::new(&bytes);
    let (body, mask) = r.frame().unwrap();
    assert_eq!(mask, 0);
    assert_eq!(body.as_slice().len(), len);
    assert!(body.as_slice().iter().all(|byte| *byte == 0x5a));
    assert!(r.is_empty());
}

#[test]
fn frame_widens_with_a_mask() {
    let mut w = Writer::new();
    w.frame(u64::MAX, |w| w.bytes(&vec![0x33; 500]));
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    let (body, mask) = r.frame().unwrap();
    assert_eq!(mask, u64::MAX);
    assert_eq!(body.as_slice().len(), 500);
    assert!(body.as_slice().iter().all(|byte| *byte == 0x33));
}

#[test]
fn frame_roundtrips_its_mask() {
    for mask in [1u64, 0x8000_0000_0000_0000, u64::MAX] {
        let mut w = Writer::new();
        w.frame(mask, |w| w.byte(7));
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let (mut body, decoded) = r.frame().unwrap();
        assert_eq!(decoded, mask);
        assert_eq!(body.byte(), Ok(7));
        assert!(body.is_empty());
    }
}

#[test]
fn frame_header_accounts_for_mask_bytes() {
    let mut w = Writer::new();
    w.frame(0x80, |_| {});
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    let (body, mask) = r.frame().unwrap();
    assert_eq!(mask, 0x80);
    assert!(body.is_empty());
}

#[test]
fn tag_roundtrips() {
    let cases = [(0u32, false), (0, true), (1, true), (7, false), (1_000_000, true)];
    for (index, has_payload) in cases {
        let mut w = Writer::new();
        w.tag(index, has_payload);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        assert_eq!(r.tag(), Ok((index, has_payload)));
    }
}

#[test]
fn tag_rejects_oversized_index() {
    let mut w = Writer::new();
    w.varint((u64::from(u32::MAX) + 1) << 1);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.tag(), Err(Error::VarintOverflow));
}

#[test]
fn reader_byte_and_array_report_eof() {
    let mut r = Reader::new(&[]);
    assert_eq!(r.byte(), Err(Error::Eof));
    assert_eq!(r.array::<4>(), Err(Error::Eof));

    let mut r = Reader::new(&[1, 2, 3]);
    assert_eq!(r.array::<4>(), Err(Error::Eof));
    assert_eq!(r.array::<3>(), Ok([1, 2, 3]));
}

#[test]
fn take_reports_declared_and_remaining() {
    let mut r = Reader::new(&[1, 2, 3]);
    assert_eq!(r.take(4), Err(Error::LengthExceedsRemaining { declared_bytes: 4, remaining_bytes: 3 }));
}

#[test]
fn length_prefixed_roundtrips() {
    let mut w = Writer::new();
    w.len_prefixed(b"apsa");
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.len_prefixed(), Ok(&b"apsa"[..]));
}

#[test]
fn varint_u32_rejects_overflow() {
    let mut w = Writer::new();
    w.varint(u64::from(u32::MAX) + 1);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.varint_u32(), Err(Error::VarintOverflow));

    let mut r = Reader::new(&[7]);
    assert_eq!(r.varint_u32(), Ok(7));
}

#[test]
fn count_rejects_more_items_than_bytes() {
    let mut w = Writer::new();
    w.varint(u64::MAX);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.count(), Err(Error::LengthExceedsRemaining { declared_bytes: usize::MAX, remaining_bytes: 0 }));
}

#[test]
fn skip_frame_advances_past_body() {
    let mut w = Writer::new();
    w.frame(3, |w| w.bytes(b"payload"));
    w.byte(9);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    r.skip_frame().unwrap();
    assert_eq!(r.byte(), Ok(9));
}

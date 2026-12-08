#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

use alloc::vec::Vec;

mod error;
mod impls;
mod seq;
mod unknown;
pub mod wire;

#[cfg(feature = "derive")]
pub use apsa_codec_derive::{Decode, Encode};
pub use error::Error;
pub use seq::{SeqIter, SeqRef};
pub use unknown::{Unknown, UnknownRef};

pub trait Encode {
    fn encode(&self, w: &mut wire::Writer);

    fn size_hint_bytes(&self) -> Option<usize> {
        None
    }

    #[doc(hidden)]
    fn encode_slice(items: &[Self], w: &mut wire::Writer)
    where
        Self: Sized,
    {
        for item in items {
            item.encode(w);
        }
    }
}

pub trait Decode<'de>: Sized {
    fn decode(r: &mut wire::Reader<'de>) -> Result<Self, Error>;

    #[doc(hidden)]
    fn decode_vec(r: &mut wire::Reader<'de>, count: usize) -> Result<Vec<Self>, Error> {
        let mut items = Vec::with_capacity(impls::prealloc::<Self>(count, r));
        for _ in 0..count {
            items.push(Self::decode(r)?);
        }
        Ok(items)
    }

    #[doc(hidden)]
    fn decode_array<const N: usize>(r: &mut wire::Reader<'de>) -> Result<[Self; N], Error> {
        let mut items = Vec::with_capacity(N);
        for _ in 0..N {
            items.push(Self::decode(r)?);
        }
        items.try_into().map_err(|_| Error::Custom("array length mismatch"))
    }
}

#[derive(Debug, Default)]
pub struct Encoder {
    writer: wire::Writer,
}

impl Encoder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_capacity_bytes(capacity_bytes: usize) -> Self {
        Self { writer: wire::Writer::with_capacity_bytes(capacity_bytes) }
    }

    pub fn encode<T: Encode + ?Sized>(&mut self, value: &T) -> &[u8] {
        value.encode(&mut self.writer);
        self.writer.as_slice()
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<u8> {
        self.writer.into_vec()
    }

    pub fn clear(&mut self) {
        self.writer.clear();
    }
}

#[must_use]
pub fn to_vec<T: Encode + ?Sized>(value: &T) -> Vec<u8> {
    match value.size_hint_bytes() {
        Some(capacity_bytes) => to_vec_with_capacity_bytes(value, capacity_bytes),
        None => {
            let mut w = wire::Writer::new();
            value.encode(&mut w);
            w.into_vec()
        }
    }
}

#[must_use]
pub fn to_vec_with_capacity_bytes<T: Encode + ?Sized>(value: &T, capacity_bytes: usize) -> Vec<u8> {
    let mut w = wire::Writer::with_capacity_bytes(capacity_bytes);
    value.encode(&mut w);
    w.into_vec()
}

pub fn encode_into<T: Encode + ?Sized>(value: &T, buf: &mut Vec<u8>) {
    let mut w = wire::Writer::from_vec(core::mem::take(buf));
    value.encode(&mut w);
    *buf = w.into_vec();
}

pub fn from_slice<'de, T: Decode<'de>>(bytes: &'de [u8]) -> Result<T, Error> {
    let (value, rest) = from_slice_prefix(bytes)?;
    let remaining_bytes = rest.len();
    if remaining_bytes == 0 { Ok(value) } else { Err(Error::TrailingBytes { remaining_bytes }) }
}

pub fn from_slice_prefix<'de, T: Decode<'de>>(bytes: &'de [u8]) -> Result<(T, &'de [u8]), Error> {
    let mut r = wire::Reader::new(bytes);
    let value = T::decode(&mut r)?;
    Ok((value, r.as_slice()))
}

#[doc(hidden)]
pub mod __private {
    pub use crate::unknown::{UnknownField, UnknownRest};
    pub use alloc::borrow::ToOwned;
    pub use alloc::vec;

    pub fn varint_len(value: u64) -> usize {
        crate::wire::varint_len(value)
    }
}

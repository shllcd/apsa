use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use core::fmt;

use apsa_codec::wire::{Reader, Writer};
use apsa_codec::{Decode, Encode};

use crate::Error;
use crate::error::into_codec_error;

pub const MAX_HEADER_NAME_BYTES: usize = 64;
pub const MAX_HEADER_VALUE_BYTES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeaderName(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeaderValue(String);

impl HeaderName {
    pub fn parse(raw: &str) -> Result<Self, Error> {
        let is_valid = !raw.is_empty()
            && raw.len() <= MAX_HEADER_NAME_BYTES
            && raw.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_');
        if is_valid { Ok(Self(raw.to_string())) } else { Err(Error::InvalidHeaderName) }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn decode_from(r: &mut Reader<'_>) -> Result<Self, Error> {
        let raw = <&str>::decode(r)?;
        Self::parse(raw)
    }
}

impl HeaderValue {
    pub fn parse(raw: &str) -> Result<Self, Error> {
        let is_valid = raw.len() <= MAX_HEADER_VALUE_BYTES && !raw.bytes().any(|byte| byte < 0x20 || byte == 0x7f);
        if is_valid { Ok(Self(raw.to_string())) } else { Err(Error::InvalidHeaderValue) }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn decode_from(r: &mut Reader<'_>) -> Result<Self, Error> {
        let raw = <&str>::decode(r)?;
        Self::parse(raw)
    }
}

impl fmt::Display for HeaderName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Display for HeaderValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Encode for HeaderName {
    fn encode(&self, w: &mut Writer) {
        self.0.encode(w);
    }
}

impl Decode<'_> for HeaderName {
    fn decode(r: &mut Reader<'_>) -> Result<Self, apsa_codec::Error> {
        Self::decode_from(r).map_err(into_codec_error)
    }
}

impl Encode for HeaderValue {
    fn encode(&self, w: &mut Writer) {
        self.0.encode(w);
    }
}

impl Decode<'_> for HeaderValue {
    fn decode(r: &mut Reader<'_>) -> Result<Self, apsa_codec::Error> {
        Self::decode_from(r).map_err(into_codec_error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetadataLimits {
    pub max_headers_count: usize,
    pub max_headers_bytes: usize,
}

impl Default for MetadataLimits {
    fn default() -> Self {
        Self { max_headers_count: 64, max_headers_bytes: 8192 }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    entries: BTreeMap<HeaderName, HeaderValue>,
}

impl Metadata {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn insert(&mut self, name: HeaderName, value: HeaderValue) -> Option<HeaderValue> {
        self.entries.insert(name, value)
    }

    #[must_use]
    pub fn get(&self, name: &HeaderName) -> Option<&HeaderValue> {
        self.entries.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&HeaderName, &HeaderValue)> {
        self.entries.iter()
    }

    pub fn decode_with(r: &mut Reader<'_>, limits: &MetadataLimits) -> Result<Self, Error> {
        let count = r.count()?;
        if count > limits.max_headers_count {
            return Err(Error::TooManyHeaders { count, max_headers_count: limits.max_headers_count });
        }
        let mut entries = BTreeMap::new();
        let mut bytes = 0usize;
        for _ in 0..count {
            let before = r.remaining_bytes();
            let name = HeaderName::decode_from(r)?;
            let value = HeaderValue::decode_from(r)?;
            bytes += before - r.remaining_bytes();
            if bytes > limits.max_headers_bytes {
                return Err(Error::HeadersTooLarge { bytes, max_headers_bytes: limits.max_headers_bytes });
            }
            entries.insert(name, value);
        }
        Ok(Self { entries })
    }
}

impl Encode for Metadata {
    fn encode(&self, w: &mut Writer) {
        w.varint(self.entries.len() as u64);
        for (name, value) in &self.entries {
            name.encode(w);
            value.encode(w);
        }
    }

    fn size_hint_bytes(&self) -> Option<usize> {
        let mut size = 0usize;
        for (name, value) in &self.entries {
            size = size.checked_add(name.size_hint_bytes()?)?;
            size = size.checked_add(value.size_hint_bytes()?)?;
        }
        size.checked_add(apsa_codec::__private::varint_len(self.entries.len() as u64))
    }
}

impl Decode<'_> for Metadata {
    fn decode(r: &mut Reader<'_>) -> Result<Self, apsa_codec::Error> {
        Self::decode_with(r, &MetadataLimits::default()).map_err(into_codec_error)
    }
}

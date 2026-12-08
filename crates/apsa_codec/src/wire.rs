use alloc::vec::Vec;

use crate::Error;

const MAX_VARINT_BYTES: usize = 10;

pub(crate) fn varint_len(value: u64) -> usize {
    (64 - (value | 1).leading_zeros() as usize).div_ceil(7)
}

fn encode_varint_bytes(mut value: u64) -> ([u8; MAX_VARINT_BYTES], usize) {
    let mut encoded = [0u8; MAX_VARINT_BYTES];
    let mut len = 0;
    while value >= 0x80 {
        encoded[len] = value as u8 | 0x80;
        value >>= 7;
        len += 1;
    }
    encoded[len] = value as u8;
    (encoded, len + 1)
}

#[inline]
fn pack_varint_groups(groups: u64) -> u64 {
    let pairs = (groups & 0x7f00_7f00_7f00_7f00) >> 1 | groups & 0x007f_007f_007f_007f;
    let quads = (pairs & 0x3fff_0000_3fff_0000) >> 2 | pairs & 0x0000_3fff_0000_3fff;
    (quads & 0x0fff_ffff_0000_0000) >> 4 | quads & 0x0000_0000_0fff_ffff
}

#[inline]
fn spread_varint_groups(value: u64) -> u64 {
    let quads = (value & 0x00ff_ffff_f000_0000) << 4 | value & 0x0000_0000_0fff_ffff;
    let pairs = (quads & 0x0fff_c000_0fff_c000) << 2 | quads & 0x0000_3fff_0000_3fff;
    (pairs & 0x3f80_3f80_3f80_3f80) << 1 | pairs & 0x007f_007f_007f_007f
}

#[derive(Debug, Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity_bytes(0)
    }

    #[must_use]
    pub fn with_capacity_bytes(capacity_bytes: usize) -> Self {
        Self { buf: Vec::with_capacity(capacity_bytes) }
    }

    pub(crate) fn from_vec(buf: Vec<u8>) -> Self {
        Self { buf }
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    #[inline]
    pub fn byte(&mut self, byte: u8) {
        self.buf.push(byte);
    }

    #[inline]
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    #[inline]
    pub fn varint(&mut self, value: u64) {
        if value < 0x80 {
            self.buf.push(value as u8);
        } else if value < 1 << 56 {
            let len = varint_len(value);
            let continuations = 0x8080_8080_8080_8080 & ((1u64 << (8 * (len - 1))) - 1);
            let start = self.buf.len();
            self.buf.extend_from_slice(&(spread_varint_groups(value) | continuations).to_le_bytes());
            self.buf.truncate(start + len);
        } else {
            self.varint_wide(value);
        }
    }

    #[cold]
    fn varint_wide(&mut self, value: u64) {
        let (encoded, len) = encode_varint_bytes(value);
        self.buf.extend_from_slice(&encoded[..len]);
    }

    #[inline]
    pub fn zigzag(&mut self, value: i64) {
        self.varint(((value << 1) ^ (value >> 63)) as u64);
    }

    #[inline]
    pub fn len_prefixed(&mut self, bytes: &[u8]) {
        self.varint(bytes.len() as u64);
        self.bytes(bytes);
    }

    #[inline]
    pub fn tag(&mut self, index: u32, is_payload_present: bool) {
        self.varint(u64::from(index) << 1 | u64::from(is_payload_present));
    }

    #[inline]
    pub fn frame(&mut self, mask: u64, f: impl FnOnce(&mut Self)) {
        let start = self.buf.len();
        self.buf.push(0);
        if mask != 0 {
            self.varint(mask);
        }
        f(self);
        let len = (self.buf.len() - start - 1) as u64;
        let header = len << 1 | u64::from(mask != 0);
        if header < 0x80 {
            self.buf[start] = header as u8;
            return;
        }
        let (encoded, encoded_len) = encode_varint_bytes(header);
        let extra = encoded_len - 1;
        self.buf.resize(self.buf.len() + extra, 0);
        let end = self.buf.len() - extra;
        self.buf.copy_within(start + 1..end, start + encoded_len);
        self.buf[start..start + encoded_len].copy_from_slice(&encoded[..encoded_len]);
    }
}

#[derive(Debug, Clone)]
pub struct Reader<'de> {
    buf: &'de [u8],
}

impl<'de> Reader<'de> {
    #[must_use]
    pub fn new(buf: &'de [u8]) -> Self {
        Self { buf }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    #[must_use]
    pub fn remaining_bytes(&self) -> usize {
        self.buf.len()
    }

    #[must_use]
    pub fn as_slice(&self) -> &'de [u8] {
        self.buf
    }

    #[inline]
    pub fn byte(&mut self) -> Result<u8, Error> {
        let (&byte, rest) = self.buf.split_first().ok_or(Error::Eof)?;
        self.buf = rest;
        Ok(byte)
    }

    #[inline]
    pub fn take(&mut self, len_bytes: usize) -> Result<&'de [u8], Error> {
        let remaining_bytes = self.buf.len();
        if len_bytes > remaining_bytes {
            return Err(Error::LengthExceedsRemaining { declared_bytes: len_bytes, remaining_bytes });
        }
        let (head, rest) = self.buf.split_at(len_bytes);
        self.buf = rest;
        Ok(head)
    }

    #[inline]
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (head, rest) = self.buf.split_first_chunk::<N>().ok_or(Error::Eof)?;
        self.buf = rest;
        Ok(*head)
    }

    #[inline]
    pub fn varint(&mut self) -> Result<u64, Error> {
        if let Some((&byte, rest)) = self.buf.split_first()
            && byte < 0x80
        {
            self.buf = rest;
            return Ok(u64::from(byte));
        }
        self.varint_multi_byte()
    }

    #[inline(never)]
    fn varint_multi_byte(&mut self) -> Result<u64, Error> {
        if let Some(chunk) = self.buf.first_chunk::<8>() {
            let word = u64::from_le_bytes(*chunk);
            let stops = !word & 0x8080_8080_8080_8080;
            if stops != 0 {
                let len = stops.trailing_zeros() as usize / 8 + 1;
                self.buf = &self.buf[len..];
                return Ok(pack_varint_groups(word & (stops ^ (stops - 1)) & 0x7f7f_7f7f_7f7f_7f7f));
            }
        }
        let mut value = 0u64;
        for shift in (0..MAX_VARINT_BYTES as u32 * 7).step_by(7) {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7f);
            if shift == 63 && bits > 1 {
                return Err(Error::VarintOverflow);
            }
            value |= bits << shift;
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Error::VarintOverflow)
    }

    #[inline]
    pub fn varint_u32(&mut self) -> Result<u32, Error> {
        u32::try_from(self.varint()?).map_err(|_| Error::VarintOverflow)
    }

    #[inline]
    pub fn length_bytes(&mut self) -> Result<usize, Error> {
        let declared_bytes = usize::try_from(self.varint()?).map_err(|_| Error::VarintOverflow)?;
        let remaining_bytes = self.buf.len();
        if declared_bytes > remaining_bytes {
            return Err(Error::LengthExceedsRemaining { declared_bytes, remaining_bytes });
        }
        Ok(declared_bytes)
    }

    #[inline]
    pub fn count(&mut self) -> Result<usize, Error> {
        self.length_bytes()
    }

    #[inline]
    pub fn zigzag(&mut self) -> Result<i64, Error> {
        let raw = self.varint()?;
        Ok((raw >> 1) as i64 ^ -((raw & 1) as i64))
    }

    #[inline]
    pub fn len_prefixed(&mut self) -> Result<&'de [u8], Error> {
        let len = self.length_bytes()?;
        self.take(len)
    }

    #[inline]
    pub fn tag(&mut self) -> Result<(u32, bool), Error> {
        let raw = self.varint()?;
        let index = u32::try_from(raw >> 1).map_err(|_| Error::VarintOverflow)?;
        Ok((index, raw & 1 == 1))
    }

    #[inline]
    pub fn frame(&mut self) -> Result<(Self, u64), Error> {
        let header = self.varint()?;
        let len = usize::try_from(header >> 1).map_err(|_| Error::VarintOverflow)?;
        let mut body = Self::new(self.take(len)?);
        let mask = if header & 1 == 1 { body.varint()? } else { 0 };
        Ok((body, mask))
    }

    pub fn skip_frame(&mut self) -> Result<(), Error> {
        self.frame().map(drop)
    }
}

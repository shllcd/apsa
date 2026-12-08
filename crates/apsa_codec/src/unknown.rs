use alloc::vec::Vec;

use crate::Error;
use crate::wire::Reader;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Unknown {
    mask: u64,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct UnknownRef<'de> {
    mask: u64,
    bytes: &'de [u8],
}

impl Unknown {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mask == 0 && self.bytes.is_empty()
    }
}

impl<'de> UnknownRef<'de> {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mask == 0 && self.bytes.is_empty()
    }

    #[must_use]
    pub fn to_owned(&self) -> Unknown {
        Unknown { mask: self.mask, bytes: self.bytes.to_vec() }
    }
}

#[doc(hidden)]
pub trait UnknownField: Sized {
    fn mask(&self) -> u64;
    fn bytes(&self) -> &[u8];
}

#[doc(hidden)]
pub trait UnknownRest<'de>: Sized {
    fn rest(body: &mut Reader<'de>, mask: u64, known_optional: u32) -> Result<Self, Error>;
}

impl UnknownField for Unknown {
    fn mask(&self) -> u64 {
        self.mask
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl UnknownField for UnknownRef<'_> {
    fn mask(&self) -> u64 {
        self.mask
    }

    fn bytes(&self) -> &[u8] {
        self.bytes
    }
}

fn unseen_mask(mask: u64, known_optional: u32) -> u64 {
    mask & u64::MAX.checked_shl(known_optional).unwrap_or(0)
}

impl<'de> UnknownRest<'de> for Unknown {
    fn rest(body: &mut Reader<'de>, mask: u64, known_optional: u32) -> Result<Self, Error> {
        let bytes = body.take(body.remaining_bytes())?.to_vec();
        Ok(Self { mask: unseen_mask(mask, known_optional), bytes })
    }
}

impl<'de: 'a, 'a> UnknownRest<'de> for UnknownRef<'a> {
    fn rest(body: &mut Reader<'de>, mask: u64, known_optional: u32) -> Result<Self, Error> {
        let bytes = body.take(body.remaining_bytes())?;
        Ok(Self { mask: unseen_mask(mask, known_optional), bytes })
    }
}

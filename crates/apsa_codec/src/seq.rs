use core::fmt;
use core::marker::PhantomData;

use crate::wire::{Reader, Writer, varint_len};
use crate::{Decode, Encode, Error};

pub struct SeqRef<'de, T> {
    bytes: &'de [u8],
    count: usize,
    _marker: PhantomData<fn() -> T>,
}

impl<'de, T: Decode<'de>> SeqRef<'de, T> {
    #[must_use]
    pub fn len(&self) -> usize {
        self.count
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn iter(&self) -> SeqIter<'de, T> {
        SeqIter { left: self.count, reader: Reader::new(self.bytes), _marker: PhantomData }
    }

    #[must_use]
    pub fn as_bytes(&self) -> &'de [u8] {
        self.bytes
    }
}

impl<T> Clone for SeqRef<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for SeqRef<'_, T> {}

impl<'de, T: Decode<'de> + fmt::Debug> fmt::Debug for SeqRef<'de, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'de, T: Decode<'de>> IntoIterator for SeqRef<'de, T> {
    type Item = T;
    type IntoIter = SeqIter<'de, T>;

    fn into_iter(self) -> SeqIter<'de, T> {
        self.iter()
    }
}

impl<'de, T: Decode<'de>> IntoIterator for &SeqRef<'de, T> {
    type Item = T;
    type IntoIter = SeqIter<'de, T>;

    fn into_iter(self) -> SeqIter<'de, T> {
        self.iter()
    }
}

impl<T> Encode for SeqRef<'_, T> {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.varint(self.count as u64);
        w.bytes(self.bytes);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        varint_len(self.count as u64).checked_add(self.bytes.len())
    }
}

impl<'de, T: Decode<'de>> Decode<'de> for SeqRef<'de, T> {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        let count = r.count()?;
        let rest = r.as_slice();
        let mut items = Reader::new(rest);
        for _ in 0..count {
            T::decode(&mut items)?;
        }
        let bytes = r.take(rest.len() - items.remaining_bytes())?;
        Ok(Self { bytes, count, _marker: PhantomData })
    }
}

pub struct SeqIter<'de, T> {
    left: usize,
    reader: Reader<'de>,
    _marker: PhantomData<fn() -> T>,
}

impl<'de, T: Decode<'de>> Iterator for SeqIter<'de, T> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        self.left = self.left.checked_sub(1)?;
        T::decode(&mut self.reader).ok()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl<'de, T: Decode<'de>> ExactSizeIterator for SeqIter<'de, T> {}

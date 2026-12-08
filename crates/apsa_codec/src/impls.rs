use alloc::borrow::{Cow, ToOwned};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::num::{NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroIsize, NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroUsize};
#[cfg(feature = "std")]
use std::collections::{HashMap, HashSet};
#[cfg(feature = "std")]
use std::hash::{BuildHasher, Hash};

use crate::wire::{Reader, Writer, varint_len};
use crate::{Decode, Encode, Error};

const PREALLOC_FLOOR_BYTES: usize = 64 * 1024;

pub(crate) fn prealloc<T>(count: usize, r: &Reader<'_>) -> usize {
    count.min(PREALLOC_FLOOR_BYTES.max(r.remaining_bytes()) / size_of::<T>().max(1))
}

impl Encode for () {
    #[inline]
    fn encode(&self, _: &mut Writer) {}

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        Some(0)
    }
}

impl Decode<'_> for () {
    #[inline]
    fn decode(_: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(())
    }
}

impl Encode for bool {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.byte(u8::from(*self));
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        Some(1)
    }
}

impl Decode<'_> for bool {
    #[inline]
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match r.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            byte => Err(Error::InvalidBool(byte)),
        }
    }
}

impl Encode for u8 {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.byte(*self);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        Some(1)
    }

    #[inline]
    fn encode_slice(items: &[Self], w: &mut Writer) {
        w.bytes(items);
    }
}

impl Decode<'_> for u8 {
    #[inline]
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        r.byte()
    }

    #[inline]
    fn decode_vec(r: &mut Reader<'_>, count: usize) -> Result<Vec<Self>, Error> {
        r.take(count).map(<[u8]>::to_vec)
    }

    #[inline]
    fn decode_array<const N: usize>(r: &mut Reader<'_>) -> Result<[Self; N], Error> {
        r.array()
    }
}

impl Encode for i8 {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.byte(*self as u8);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        Some(1)
    }
}

impl Decode<'_> for i8 {
    #[inline]
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        r.byte().map(|byte| byte as i8)
    }
}

macro_rules! unsigned {
    ($($ty:ty),+) => {$(
        impl Encode for $ty {
            #[inline]
            fn encode(&self, w: &mut Writer) {
                w.varint(*self as u64);
            }

            #[inline]
            fn size_hint_bytes(&self) -> Option<usize> {
                Some(varint_len(*self as u64))
            }
        }

        impl Decode<'_> for $ty {
            #[inline]
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                <$ty>::try_from(r.varint()?).map_err(|_| Error::VarintOverflow)
            }
        }
    )+};
}

macro_rules! signed {
    ($($ty:ty),+) => {$(
        impl Encode for $ty {
            #[inline]
            fn encode(&self, w: &mut Writer) {
                w.zigzag(*self as i64);
            }

            #[inline]
            fn size_hint_bytes(&self) -> Option<usize> {
                let value = *self as i64;
                Some(varint_len(((value << 1) ^ (value >> 63)) as u64))
            }
        }

        impl Decode<'_> for $ty {
            #[inline]
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                <$ty>::try_from(r.zigzag()?).map_err(|_| Error::VarintOverflow)
            }
        }
    )+};
}

unsigned!(u16, u32, u64, usize);
signed!(i16, i32, i64, isize);

macro_rules! non_zero {
    ($($ty:ty => $inner:ty),+ $(,)?) => {$(
        impl Encode for $ty {
            #[inline]
            fn encode(&self, w: &mut Writer) {
                self.get().encode(w);
            }

            #[inline]
            fn size_hint_bytes(&self) -> Option<usize> {
                self.get().size_hint_bytes()
            }
        }

        impl Decode<'_> for $ty {
            #[inline]
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                Self::new(<$inner>::decode(r)?).ok_or(Error::ZeroValue)
            }
        }
    )+};
}

non_zero! {
    NonZeroU8 => u8, NonZeroU16 => u16, NonZeroU32 => u32, NonZeroU64 => u64, NonZeroUsize => usize,
    NonZeroI8 => i8, NonZeroI16 => i16, NonZeroI32 => i32, NonZeroI64 => i64, NonZeroIsize => isize,
}

macro_rules! float {
    ($($ty:ty),+) => {$(
        impl Encode for $ty {
            #[inline]
            fn encode(&self, w: &mut Writer) {
                w.bytes(&self.to_le_bytes());
            }

            #[inline]
            fn size_hint_bytes(&self) -> Option<usize> {
                Some(size_of::<$ty>())
            }
        }

        impl Decode<'_> for $ty {
            #[inline]
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                r.array().map(<$ty>::from_le_bytes)
            }
        }
    )+};
}

float!(f32, f64);

impl Encode for str {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.len_prefixed(self.as_bytes());
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        varint_len(self.len() as u64).checked_add(self.len())
    }
}

impl<'de: 'a, 'a> Decode<'de> for &'a str {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        core::str::from_utf8(r.len_prefixed()?).map_err(|_| Error::InvalidUtf8)
    }
}

impl<'de: 'a, 'a> Decode<'de> for &'a [u8] {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        r.len_prefixed()
    }
}

impl<'de: 'a, 'a> Decode<'de> for Cow<'a, str> {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        <&str>::decode(r).map(Cow::Borrowed)
    }
}

impl<'de: 'a, 'a> Decode<'de> for Cow<'a, [u8]> {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        <&[u8]>::decode(r).map(Cow::Borrowed)
    }
}

impl Encode for String {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        self.as_str().encode(w);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        self.as_str().size_hint_bytes()
    }
}

impl Decode<'_> for String {
    #[inline]
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        <&str>::decode(r).map(str::to_owned)
    }
}

impl<T: Encode + ?Sized> Encode for &T {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        (**self).encode(w);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        (**self).size_hint_bytes()
    }
}

impl<T: Encode + ToOwned + ?Sized> Encode for Cow<'_, T> {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        (**self).encode(w);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        (**self).size_hint_bytes()
    }
}

macro_rules! shared_str {
    ($($ptr:ident),+) => {$(
        impl Decode<'_> for $ptr<str> {
            #[inline]
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                <&str>::decode(r).map(<$ptr<str>>::from)
            }
        }

        impl<'de, T: Decode<'de>> Decode<'de> for $ptr<[T]> {
            #[inline]
            fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
                Vec::<T>::decode(r).map(<$ptr<[T]>>::from)
            }
        }
    )+};
}

shared_str!(Box, Rc, Arc);

macro_rules! pointer {
    ($($ptr:ident),+) => {$(
        impl<T: Encode + ?Sized> Encode for $ptr<T> {
            #[inline]
            fn encode(&self, w: &mut Writer) {
                (**self).encode(w);
            }

            #[inline]
            fn size_hint_bytes(&self) -> Option<usize> {
                (**self).size_hint_bytes()
            }
        }

        impl<'de, T: Decode<'de>> Decode<'de> for $ptr<T> {
            #[inline]
            fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
                T::decode(r).map($ptr::new)
            }
        }
    )+};
}

pointer!(Box, Rc, Arc);

impl<T: Encode> Encode for [T] {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.varint(self.len() as u64);
        T::encode_slice(self, w);
    }

    fn size_hint_bytes(&self) -> Option<usize> {
        let mut size = varint_len(self.len() as u64);
        for item in self {
            size = size.checked_add(item.size_hint_bytes()?)?;
        }
        Some(size)
    }
}

impl<T: Encode> Encode for Vec<T> {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        self.as_slice().encode(w);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        self.as_slice().size_hint_bytes()
    }
}

impl<'de, T: Decode<'de>> Decode<'de> for Vec<T> {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        let count = r.count()?;
        T::decode_vec(r, count)
    }
}

impl<T: Encode> Encode for VecDeque<T> {
    fn encode(&self, w: &mut Writer) {
        w.varint(self.len() as u64);
        let (front, back) = self.as_slices();
        T::encode_slice(front, w);
        T::encode_slice(back, w);
    }
}

impl<'de, T: Decode<'de>> Decode<'de> for VecDeque<T> {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        Vec::<T>::decode(r).map(Self::from)
    }
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        T::encode_slice(self, w);
    }

    fn size_hint_bytes(&self) -> Option<usize> {
        let mut size = 0usize;
        for item in self {
            size = size.checked_add(item.size_hint_bytes()?)?;
        }
        Some(size)
    }
}

impl<'de, T: Decode<'de>, const N: usize> Decode<'de> for [T; N] {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        T::decode_array(r)
    }
}

impl<T: Encode> Encode for Option<T> {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        match self {
            None => w.byte(0),
            Some(value) => {
                w.byte(1);
                value.encode(w);
            }
        }
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        match self {
            None => Some(1),
            Some(value) => value.size_hint_bytes()?.checked_add(1),
        }
    }
}

impl<'de, T: Decode<'de>> Decode<'de> for Option<T> {
    #[inline]
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        if bool::decode(r)? { T::decode(r).map(Some) } else { Ok(None) }
    }
}

fn encode_iter<'a, T: Encode + 'a>(w: &mut Writer, len: usize, items: impl Iterator<Item = &'a T>) {
    w.varint(len as u64);
    for item in items {
        item.encode(w);
    }
}

fn encode_pairs<'a, K: Encode + 'a, V: Encode + 'a>(w: &mut Writer, len: usize, pairs: impl Iterator<Item = (&'a K, &'a V)>) {
    w.varint(len as u64);
    for (key, value) in pairs {
        key.encode(w);
        value.encode(w);
    }
}

#[cfg(feature = "std")]
impl<T: Encode, S> Encode for HashSet<T, S> {
    fn encode(&self, w: &mut Writer) {
        encode_iter(w, self.len(), self.iter());
    }
}

#[cfg(feature = "std")]
impl<'de, T: Decode<'de> + Eq + Hash, S: BuildHasher + Default> Decode<'de> for HashSet<T, S> {
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        let count = r.count()?;
        let mut set = Self::with_capacity_and_hasher(prealloc::<T>(count, r), S::default());
        for _ in 0..count {
            set.insert(T::decode(r)?);
        }
        Ok(set)
    }
}

impl<T: Encode> Encode for BTreeSet<T> {
    fn encode(&self, w: &mut Writer) {
        encode_iter(w, self.len(), self.iter());
    }
}

impl<'de, T: Decode<'de> + Ord> Decode<'de> for BTreeSet<T> {
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        let count = r.count()?;
        let mut set = Self::new();
        for _ in 0..count {
            set.insert(T::decode(r)?);
        }
        Ok(set)
    }
}

#[cfg(feature = "std")]
impl<K: Encode, V: Encode, S> Encode for HashMap<K, V, S> {
    fn encode(&self, w: &mut Writer) {
        encode_pairs(w, self.len(), self.iter());
    }
}

#[cfg(feature = "std")]
impl<'de, K: Decode<'de> + Eq + Hash, V: Decode<'de>, S: BuildHasher + Default> Decode<'de> for HashMap<K, V, S> {
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        let count = r.count()?;
        let mut map = Self::with_capacity_and_hasher(prealloc::<(K, V)>(count, r), S::default());
        for _ in 0..count {
            map.insert(K::decode(r)?, V::decode(r)?);
        }
        Ok(map)
    }
}

impl<K: Encode, V: Encode> Encode for BTreeMap<K, V> {
    fn encode(&self, w: &mut Writer) {
        encode_pairs(w, self.len(), self.iter());
    }
}

impl<'de, K: Decode<'de> + Ord, V: Decode<'de>> Decode<'de> for BTreeMap<K, V> {
    fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
        let count = r.count()?;
        let mut map = Self::new();
        for _ in 0..count {
            map.insert(K::decode(r)?, V::decode(r)?);
        }
        Ok(map)
    }
}

macro_rules! tuple {
    ($($name:ident),+) => {
        impl<$($name: Encode),+> Encode for ($($name,)+) {
            #[inline]
            #[expect(non_snake_case, reason = "bindings reuse the type parameter names")]
            fn encode(&self, w: &mut Writer) {
                let ($($name,)+) = self;
                $($name.encode(w);)+
            }

            #[expect(non_snake_case, reason = "bindings reuse the type parameter names")]
            fn size_hint_bytes(&self) -> Option<usize> {
                let ($($name,)+) = self;
                let mut size = 0usize;
                $(size = size.checked_add($name.size_hint_bytes()?)?;)+
                Some(size)
            }
        }

        impl<'de, $($name: Decode<'de>),+> Decode<'de> for ($($name,)+) {
            #[inline]
            fn decode(r: &mut Reader<'de>) -> Result<Self, Error> {
                Ok(($($name::decode(r)?,)+))
            }
        }
    };
}

tuple!(A);
tuple!(A, B);
tuple!(A, B, C);
tuple!(A, B, C, D);
tuple!(A, B, C, D, E);
tuple!(A, B, C, D, E, F);

#[cfg(feature = "bytes")]
impl Encode for bytes::Bytes {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.len_prefixed(self);
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        varint_len(self.len() as u64).checked_add(self.len())
    }
}

#[cfg(feature = "bytes")]
impl Decode<'_> for bytes::Bytes {
    #[inline]
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        r.len_prefixed().map(Self::copy_from_slice)
    }
}

#[cfg(feature = "uuid")]
impl Encode for uuid::Uuid {
    #[inline]
    fn encode(&self, w: &mut Writer) {
        w.bytes(self.as_bytes());
    }

    #[inline]
    fn size_hint_bytes(&self) -> Option<usize> {
        Some(16)
    }
}

#[cfg(feature = "uuid")]
impl Decode<'_> for uuid::Uuid {
    #[inline]
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        r.array().map(Self::from_bytes)
    }
}

use uuid::Uuid;

use crate::descriptor::FieldKind;
use crate::error::{Error, Result};
use crate::layout::LayoutKind;

pub trait KeyPart {
    fn encode_key(&self, out: &mut Vec<u8>);
}

pub fn encode_key(part: &impl KeyPart) -> Vec<u8> {
    let mut out = Vec::new();
    part.encode_key(&mut out);
    out
}

pub(crate) fn push_escaped(out: &mut Vec<u8>, bytes: &[u8]) {
    for &byte in bytes {
        if byte == 0 {
            out.extend_from_slice(&[0, 0xFF]);
        } else {
            out.push(byte);
        }
    }
    out.extend_from_slice(&[0, 0]);
}

pub(crate) fn push_unsigned(out: &mut Vec<u8>, value: u64, width: usize) {
    let encoded = value.to_be_bytes();
    out.extend_from_slice(&encoded[8 - width..]);
}

pub(crate) fn push_signed(out: &mut Vec<u8>, value: i64, width: usize) {
    let shifted = (value as u64) ^ (1u64 << (width * 8 - 1));
    push_unsigned(out, shifted, width);
}

pub(crate) fn push_float32(out: &mut Vec<u8>, value: f32) {
    let bits = value.to_bits();
    let ordered = if bits & (1 << 31) != 0 { !bits } else { bits | (1 << 31) };
    out.extend_from_slice(&ordered.to_be_bytes());
}

pub(crate) fn push_float64(out: &mut Vec<u8>, value: f64) {
    let bits = value.to_bits();
    let ordered = if bits & (1 << 63) != 0 { !bits } else { bits | (1 << 63) };
    out.extend_from_slice(&ordered.to_be_bytes());
}

pub(crate) fn scope_hash(parts: impl IntoIterator<Item = &'static str>) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &byte in part.as_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xFF;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

macro_rules! unsigned_key {
    ($($ty:ty),+) => {$(
        impl KeyPart for $ty {
            fn encode_key(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_be_bytes());
            }
        }
    )+};
}

unsigned_key!(u8, u16, u32, u64, usize);

macro_rules! signed_key {
    ($($ty:ty),+) => {$(
        impl KeyPart for $ty {
            fn encode_key(&self, out: &mut Vec<u8>) {
                let width = core::mem::size_of::<$ty>();
                push_signed(out, *self as i64, width);
            }
        }
    )+};
}

signed_key!(i8, i16, i32, i64, isize);

impl KeyPart for bool {
    fn encode_key(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }
}

impl KeyPart for f32 {
    fn encode_key(&self, out: &mut Vec<u8>) {
        push_float32(out, *self);
    }
}

impl KeyPart for f64 {
    fn encode_key(&self, out: &mut Vec<u8>) {
        push_float64(out, *self);
    }
}

impl KeyPart for str {
    fn encode_key(&self, out: &mut Vec<u8>) {
        push_escaped(out, self.as_bytes());
    }
}

impl KeyPart for String {
    fn encode_key(&self, out: &mut Vec<u8>) {
        self.as_str().encode_key(out);
    }
}

impl KeyPart for [u8] {
    fn encode_key(&self, out: &mut Vec<u8>) {
        push_escaped(out, self);
    }
}

impl KeyPart for Vec<u8> {
    fn encode_key(&self, out: &mut Vec<u8>) {
        self.as_slice().encode_key(out);
    }
}

impl KeyPart for Uuid {
    fn encode_key(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.as_bytes());
    }
}

impl<T: KeyPart + ?Sized> KeyPart for &T {
    fn encode_key(&self, out: &mut Vec<u8>) {
        (**self).encode_key(out);
    }
}

impl<T: KeyPart> KeyPart for Option<T> {
    fn encode_key(&self, out: &mut Vec<u8>) {
        match self {
            None => out.push(0),
            Some(value) => {
                out.push(1);
                value.encode_key(out);
            }
        }
    }
}

macro_rules! tuple_key {
    ($($index:tt => $ty:ident),+) => {
        impl<$($ty: KeyPart),+> KeyPart for ($($ty,)+) {
            fn encode_key(&self, out: &mut Vec<u8>) {
                $(self.$index.encode_key(out);)+
            }
        }
    };
}

tuple_key!(0 => A);
tuple_key!(0 => A, 1 => B);
tuple_key!(0 => A, 1 => B, 2 => C);
tuple_key!(0 => A, 1 => B, 2 => C, 3 => D);
tuple_key!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E);
tuple_key!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F);

pub(crate) fn field_key_variants(kind: &LayoutKind, raw: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut cursor = Slice::new(raw);
    variants_one(kind, &mut cursor)
}

fn variants_one(kind: &LayoutKind, cursor: &mut Slice<'_>) -> Result<Vec<Vec<u8>>> {
    match kind {
        LayoutKind::Optional(inner) => {
            let marker = cursor.byte()?;
            match marker {
                0 => Ok(Vec::new()),
                1 => variants_one(inner, cursor),
                other => Err(Error::InvalidInput { reason: format!("invalid option marker {other}") }),
            }
        }
        LayoutKind::List(element) | LayoutKind::Vec(element) => {
            let count = cursor.varint()?;
            let mut seen = Vec::new();
            for _ in 0..count {
                for variant in variants_one(element, cursor)? {
                    if !seen.contains(&variant) {
                        seen.push(variant);
                    }
                }
            }
            Ok(seen)
        }
        LayoutKind::Map(_, _) | LayoutKind::Scalar(FieldKind::Struct) => {
            Err(Error::InvalidInput { reason: "structs and maps cannot be index key parts".to_owned() })
        }
        _ => {
            let mut out = Vec::new();
            encode_one(kind, cursor, &mut out)?;
            Ok(vec![out])
        }
    }
}

fn encode_one(kind: &LayoutKind, cursor: &mut Slice<'_>, out: &mut Vec<u8>) -> Result<()> {
    match kind {
        LayoutKind::Optional(inner) => {
            let marker = cursor.byte()?;
            match marker {
                0 => {}
                1 => encode_one(inner, cursor, out)?,
                other => return Err(Error::InvalidInput { reason: format!("invalid option marker {other}") }),
            }
        }
        LayoutKind::List(element) | LayoutKind::Vec(element) => {
            let count = cursor.varint()?;
            for _ in 0..count {
                encode_one(element, cursor, out)?;
            }
        }
        LayoutKind::Map(key, value) => {
            let count = cursor.varint()?;
            for _ in 0..count {
                encode_one(key, cursor, out)?;
                encode_one(value, cursor, out)?;
            }
        }
        LayoutKind::Scalar(scalar) => encode_scalar(*scalar, cursor, out)?,
    }
    Ok(())
}

fn encode_scalar(kind: FieldKind, cursor: &mut Slice<'_>, out: &mut Vec<u8>) -> Result<()> {
    match kind {
        FieldKind::Bool => {
            out.push(cursor.byte()?);
        }
        FieldKind::U8 => {
            out.push(cursor.byte()?);
        }
        FieldKind::I8 => {
            push_signed(out, i64::from(cursor.byte()? as i8), 1);
        }
        FieldKind::U16 => {
            push_unsigned(out, cursor.varint()?, 2);
        }
        FieldKind::U32 => {
            push_unsigned(out, cursor.varint()?, 4);
        }
        FieldKind::U64 | FieldKind::Time => {
            push_unsigned(out, cursor.varint()?, 8);
        }
        FieldKind::I16 => {
            push_signed(out, cursor.zigzag()?, 2);
        }
        FieldKind::I32 => {
            push_signed(out, cursor.zigzag()?, 4);
        }
        FieldKind::I64 => {
            push_signed(out, cursor.zigzag()?, 8);
        }
        FieldKind::F32 => {
            let bytes = cursor.take(4)?;
            let value = f32::from_le_bytes(bytes.try_into().map_err(|_| Error::InvalidInput { reason: "short f32".to_owned() })?);
            push_float32(out, value);
        }
        FieldKind::F64 => {
            let bytes = cursor.take(8)?;
            let value = f64::from_le_bytes(bytes.try_into().map_err(|_| Error::InvalidInput { reason: "short f64".to_owned() })?);
            push_float64(out, value);
        }
        FieldKind::Uuid => {
            out.extend_from_slice(cursor.take(16)?);
        }
        FieldKind::Bytes | FieldKind::Str => {
            let bytes = cursor.len_prefixed()?;
            push_escaped(out, bytes);
        }
        FieldKind::Enum => {
            push_unsigned(out, cursor.varint()?, 4);
        }
        FieldKind::Struct => {
            cursor.skip_frame()?;
        }
        FieldKind::Optional(_) | FieldKind::List(_) | FieldKind::Vec(_) | FieldKind::Map(_, _) => {
            return Err(Error::InvalidInput { reason: "nested kind where a scalar was expected".to_owned() });
        }
    }
    Ok(())
}

pub(crate) fn skip_key_part(kind: &LayoutKind, cursor: &mut Slice<'_>) -> Result<()> {
    match kind {
        LayoutKind::Scalar(FieldKind::Bool | FieldKind::U8 | FieldKind::I8) => {
            cursor.byte()?;
        }
        LayoutKind::Scalar(FieldKind::U16 | FieldKind::I16) => {
            cursor.take(2)?;
        }
        LayoutKind::Scalar(FieldKind::U32 | FieldKind::I32 | FieldKind::F32 | FieldKind::Enum) => {
            cursor.take(4)?;
        }
        LayoutKind::Scalar(FieldKind::U64 | FieldKind::I64 | FieldKind::Time | FieldKind::F64) => {
            cursor.take(8)?;
        }
        LayoutKind::Scalar(FieldKind::Uuid) => {
            cursor.take(16)?;
        }
        LayoutKind::Scalar(FieldKind::Bytes | FieldKind::Str) => loop {
            if cursor.byte()? != 0 {
                continue;
            }
            match cursor.byte()? {
                0 => break,
                0xFF => continue,
                other => {
                    return Err(Error::InvalidInput { reason: format!("invalid escaped key byte {other}") });
                }
            }
        },
        LayoutKind::Scalar(FieldKind::Struct) | LayoutKind::Map(_, _) => {
            return Err(Error::InvalidInput { reason: "structs and maps cannot be index key parts".to_owned() });
        }
        LayoutKind::Optional(inner) => match cursor.byte()? {
            0 => {}
            1 => skip_key_part(inner, cursor)?,
            other => return Err(Error::InvalidInput { reason: format!("invalid option marker {other}") }),
        },
        LayoutKind::List(element) | LayoutKind::Vec(element) => skip_key_part(element, cursor)?,
        LayoutKind::Scalar(FieldKind::Optional(_) | FieldKind::List(_) | FieldKind::Vec(_) | FieldKind::Map(_, _)) => {
            return Err(Error::InvalidInput { reason: "nested kind where a scalar was expected".to_owned() });
        }
    }
    Ok(())
}

pub(crate) struct Slice<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Slice<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub(crate) fn remaining(&self) -> &'a [u8] {
        self.bytes.get(self.position..).unwrap_or(&[])
    }

    pub(crate) fn byte(&mut self) -> Result<u8> {
        let byte =
            *self.bytes.get(self.position).ok_or_else(|| Error::InvalidInput { reason: "unexpected end of field bytes".to_owned() })?;
        self.position += 1;
        Ok(byte)
    }

    pub(crate) fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.position.checked_add(len).ok_or_else(|| Error::InvalidInput { reason: "field length overflow".to_owned() })?;
        let slice = self.bytes.get(self.position..end).ok_or_else(|| Error::InvalidInput { reason: "field bytes exhausted".to_owned() })?;
        self.position = end;
        Ok(slice)
    }

    pub(crate) fn varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7F);
            if shift == 63 && bits > 1 {
                return Err(Error::InvalidInput { reason: "varint overflow".to_owned() });
            }
            value |= bits << shift;
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Error::InvalidInput { reason: "varint overflow".to_owned() })
    }

    pub(crate) fn zigzag(&mut self) -> Result<i64> {
        let raw = self.varint()?;
        Ok((raw >> 1) as i64 ^ -((raw & 1) as i64))
    }

    pub(crate) fn len_prefixed(&mut self) -> Result<&'a [u8]> {
        let len = usize::try_from(self.varint()?).map_err(|_| Error::InvalidInput { reason: "length overflow".to_owned() })?;
        self.take(len)
    }

    pub(crate) fn skip_frame(&mut self) -> Result<()> {
        let header = self.varint()?;
        if header & 1 != 0 {
            self.varint()?;
        }
        let len = usize::try_from(header >> 1).map_err(|_| Error::InvalidInput { reason: "frame length overflow".to_owned() })?;
        self.take(len)?;
        Ok(())
    }
}

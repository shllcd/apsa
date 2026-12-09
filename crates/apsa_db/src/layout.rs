use std::collections::BTreeMap;

use apsa_codec::wire::{Reader, Writer};

use crate::descriptor::{FieldKind, TableDescriptor};
use crate::error::{Error, Result};
use crate::key::Slice;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LayoutKind {
    Scalar(FieldKind),
    Optional(Box<LayoutKind>),
    List(Box<LayoutKind>),
    Vec(Box<LayoutKind>),
    Map(Box<LayoutKind>, Box<LayoutKind>),
}

impl LayoutKind {
    pub(crate) fn from_kind(kind: FieldKind) -> Self {
        match kind {
            FieldKind::Optional(inner) => Self::Optional(Box::new(Self::from_kind(*inner))),
            FieldKind::List(inner) => Self::List(Box::new(Self::from_kind(*inner))),
            FieldKind::Vec(inner) => Self::Vec(Box::new(Self::from_kind(*inner))),
            FieldKind::Map(key, value) => Self::Map(Box::new(Self::from_kind(*key)), Box::new(Self::from_kind(*value))),
            other => Self::Scalar(other),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayoutField {
    pub(crate) id: u32,
    pub(crate) kind: LayoutKind,
    pub(crate) is_optional: bool,
    pub(crate) default: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct Layout {
    pub(crate) fields: Vec<LayoutField>,
}

impl Layout {
    pub(crate) fn from_table(table: &TableDescriptor) -> Self {
        Self {
            fields: table
                .fields
                .iter()
                .map(|field| LayoutField {
                    id: field.id,
                    kind: LayoutKind::from_kind(field.kind),
                    is_optional: field.is_optional,
                    default: field.default.map(<[u8]>::to_vec),
                })
                .collect(),
        }
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.varint(self.fields.len() as u64);
        for field in &self.fields {
            writer.varint(u64::from(field.id));
            encode_kind(&field.kind, &mut writer);
            writer.byte(u8::from(field.is_optional));
            match &field.default {
                None => writer.varint(0),
                Some(bytes) => {
                    writer.varint(bytes.len() as u64 + 1);
                    writer.bytes(bytes);
                }
            }
        }
        writer.into_vec()
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self> {
        let mut cursor = Slice::new(bytes);
        let count = usize::try_from(cursor.varint()?).map_err(|_| Error::Migration { reason: "layout field count overflow".to_owned() })?;
        let mut fields = Vec::with_capacity(count);
        for _ in 0..count {
            let id = u32::try_from(cursor.varint()?).map_err(|_| Error::Migration { reason: "layout field id overflow".to_owned() })?;
            let kind = decode_kind(&mut cursor)?;
            let is_optional = cursor.byte()? != 0;
            let marker =
                usize::try_from(cursor.varint()?).map_err(|_| Error::Migration { reason: "layout default length overflow".to_owned() })?;
            let default = if marker == 0 { None } else { Some(cursor.take(marker - 1)?.to_vec()) };
            fields.push(LayoutField { id, kind, is_optional, default });
        }
        Ok(Self { fields })
    }

    pub(crate) fn field(&self, id: u32) -> Option<&LayoutField> {
        self.fields.iter().find(|field| field.id == id)
    }
}

fn encode_kind(kind: &LayoutKind, writer: &mut Writer) {
    match kind {
        LayoutKind::Scalar(scalar) => encode_scalar(*scalar, writer),
        LayoutKind::Optional(inner) => {
            writer.byte(18);
            encode_kind(inner, writer);
        }
        LayoutKind::List(inner) => {
            writer.byte(19);
            encode_kind(inner, writer);
        }
        LayoutKind::Vec(inner) => {
            writer.byte(20);
            encode_kind(inner, writer);
        }
        LayoutKind::Map(key, value) => {
            writer.byte(21);
            encode_kind(key, writer);
            encode_kind(value, writer);
        }
    }
}

fn encode_scalar(kind: FieldKind, writer: &mut Writer) {
    let tag = match kind {
        FieldKind::Bool => 1,
        FieldKind::U8 => 2,
        FieldKind::U16 => 3,
        FieldKind::U32 => 4,
        FieldKind::U64 => 5,
        FieldKind::I8 => 6,
        FieldKind::I16 => 7,
        FieldKind::I32 => 8,
        FieldKind::I64 => 9,
        FieldKind::F32 => 10,
        FieldKind::F64 => 11,
        FieldKind::Uuid => 12,
        FieldKind::Time => 13,
        FieldKind::Bytes => 14,
        FieldKind::Str => 15,
        FieldKind::Enum => 16,
        FieldKind::Struct => 17,
        FieldKind::Optional(_) | FieldKind::List(_) | FieldKind::Vec(_) | FieldKind::Map(_, _) => 17,
    };
    writer.byte(tag);
}

fn decode_kind(cursor: &mut Slice<'_>) -> Result<LayoutKind> {
    Ok(match cursor.byte()? {
        1 => LayoutKind::Scalar(FieldKind::Bool),
        2 => LayoutKind::Scalar(FieldKind::U8),
        3 => LayoutKind::Scalar(FieldKind::U16),
        4 => LayoutKind::Scalar(FieldKind::U32),
        5 => LayoutKind::Scalar(FieldKind::U64),
        6 => LayoutKind::Scalar(FieldKind::I8),
        7 => LayoutKind::Scalar(FieldKind::I16),
        8 => LayoutKind::Scalar(FieldKind::I32),
        9 => LayoutKind::Scalar(FieldKind::I64),
        10 => LayoutKind::Scalar(FieldKind::F32),
        11 => LayoutKind::Scalar(FieldKind::F64),
        12 => LayoutKind::Scalar(FieldKind::Uuid),
        13 => LayoutKind::Scalar(FieldKind::Time),
        14 => LayoutKind::Scalar(FieldKind::Bytes),
        15 => LayoutKind::Scalar(FieldKind::Str),
        16 => LayoutKind::Scalar(FieldKind::Enum),
        17 => LayoutKind::Scalar(FieldKind::Struct),
        18 => LayoutKind::Optional(Box::new(decode_kind(cursor)?)),
        19 => LayoutKind::List(Box::new(decode_kind(cursor)?)),
        20 => LayoutKind::Vec(Box::new(decode_kind(cursor)?)),
        21 => LayoutKind::Map(Box::new(decode_kind(cursor)?), Box::new(decode_kind(cursor)?)),
        other => return Err(Error::Migration { reason: format!("unknown field kind tag {other}") }),
    })
}

#[derive(Clone, Debug)]
pub(crate) struct SplitField {
    pub(crate) id: u32,
    pub(crate) present: bool,
    pub(crate) bytes: Vec<u8>,
}

pub(crate) fn split_fields(layout: &Layout, row: &[u8]) -> Result<Vec<SplitField>> {
    let mut reader = Reader::new(row);
    let (mut body, mask) = reader.frame().map_err(|error| Error::Migration { reason: format!("row frame is invalid: {error}") })?;
    let mut optional_index = 0u32;
    let mut fields = Vec::with_capacity(layout.fields.len());
    for field in &layout.fields {
        let bit = field.is_optional && optional_index < 64 && mask & (1u64 << optional_index) != 0;
        if field.is_optional {
            optional_index += 1;
        }
        let present = if field.is_optional { bit } else { !(body.is_empty() && field.default.is_some()) };
        if !present {
            fields.push(SplitField { id: field.id, present: false, bytes: Vec::new() });
            continue;
        }
        let before = body.as_slice();
        skip_kind(&field.kind, &mut body)?;
        let after = body.as_slice();
        let length = before.len() - after.len();
        let bytes = before.get(..length).unwrap_or(&[]).to_vec();
        fields.push(SplitField { id: field.id, present: true, bytes });
    }
    Ok(fields)
}

pub(crate) fn join_fields(layout: &Layout, values: &BTreeMap<u32, Option<Vec<u8>>>) -> Result<Vec<u8>> {
    let mut enclosed = Vec::new();
    let mut mask = 0u64;
    let mut optional_index = 0u32;
    for field in &layout.fields {
        let present = matches!(values.get(&field.id), Some(Some(_)));
        if field.is_optional {
            if present {
                if optional_index >= 64 {
                    return Err(Error::Migration { reason: "more than 64 optional fields".to_owned() });
                }
                mask |= 1u64 << optional_index;
            }
            optional_index += 1;
        }
        match values.get(&field.id) {
            Some(Some(bytes)) => enclosed.push(bytes.clone()),
            _ if field.is_optional => {}
            _ => match &field.default {
                Some(default) => enclosed.push(default.clone()),
                None => {
                    return Err(Error::Migration { reason: format!("required field {} has no value", field.id) });
                }
            },
        }
    }
    let mut writer = Writer::new();
    writer.frame(mask, |writer| {
        for bytes in &enclosed {
            writer.bytes(bytes);
        }
    });
    Ok(writer.into_vec())
}

fn skip_kind(kind: &LayoutKind, reader: &mut Reader<'_>) -> Result<()> {
    match kind {
        LayoutKind::Scalar(scalar) => skip_scalar(*scalar, reader),
        LayoutKind::Optional(inner) => match reader.byte() {
            Ok(0) => Ok(()),
            Ok(1) => skip_kind(inner, reader),
            Ok(other) => Err(Error::Migration { reason: format!("invalid option marker {other}") }),
            Err(error) => Err(Error::Migration { reason: error.to_string() }),
        },
        LayoutKind::List(inner) | LayoutKind::Vec(inner) => {
            let count = reader.count().map_err(|error| Error::Migration { reason: error.to_string() })?;
            for _ in 0..count {
                skip_kind(inner, reader)?;
            }
            Ok(())
        }
        LayoutKind::Map(key, value) => {
            let count = reader.count().map_err(|error| Error::Migration { reason: error.to_string() })?;
            for _ in 0..count {
                skip_kind(key, reader)?;
                skip_kind(value, reader)?;
            }
            Ok(())
        }
    }
}

fn skip_scalar(kind: FieldKind, reader: &mut Reader<'_>) -> Result<()> {
    let result = match kind {
        FieldKind::Bool | FieldKind::U8 | FieldKind::I8 => reader.byte().map(drop),
        FieldKind::U16 | FieldKind::U32 | FieldKind::U64 | FieldKind::Time => reader.varint().map(drop),
        FieldKind::I16 | FieldKind::I32 | FieldKind::I64 => reader.zigzag().map(drop),
        FieldKind::F32 => reader.take(4).map(drop),
        FieldKind::F64 => reader.take(8).map(drop),
        FieldKind::Uuid => reader.take(16).map(drop),
        FieldKind::Bytes | FieldKind::Str => reader.len_prefixed().map(drop),
        FieldKind::Enum => reader.varint().map(drop),
        FieldKind::Struct => reader.skip_frame(),
        FieldKind::Optional(_) | FieldKind::List(_) | FieldKind::Vec(_) | FieldKind::Map(_, _) => {
            return Err(Error::Migration { reason: "nested scalar kind".to_owned() });
        }
    };
    result.map_err(|error| Error::Migration { reason: error.to_string() })
}

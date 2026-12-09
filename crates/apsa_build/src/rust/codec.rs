use std::collections::BTreeMap;

use apsa_idl::{DefaultValue, Enum, Field, Ty, Union};

use crate::error::BuildError;
use crate::naming::{rust_ident, rust_string};

use super::Renderer;
use super::data::{backing_type, sorted_fields};

type Names = BTreeMap<u16, String>;

fn varint_len(value: &str) -> String {
    format!("(64 - ({value} | 1).leading_zeros() as usize).div_ceil(7)")
}

fn varint_size(value: u64) -> usize {
    let mut remaining = value;
    let mut bytes = 1;
    while remaining >= 0x80 {
        remaining >>= 7;
        bytes += 1;
    }
    bytes
}

fn optional_bits(fields: &[&Field]) -> Vec<(usize, u16)> {
    fields.iter().filter(|field| field.ty.is_optional()).enumerate().map(|(bit, field)| (bit, field.id)).collect()
}

fn mask_expr(fields: &[&Field], names: &Names) -> String {
    let mut parts = Vec::new();
    for (bit, id) in optional_bits(fields) {
        if let Some(name) = names.get(&id) {
            if bit == 0 {
                parts.push(format!("u64::from({name}.is_some())"));
            } else {
                parts.push(format!("u64::from({name}.is_some()) << {bit}"));
            }
        }
    }
    if parts.is_empty() { String::from("0u64") } else { parts.join(" | ") }
}

fn encode_write(renderer: &mut Renderer<'_>, field: &Field, names: &Names) {
    let Some(name) = names.get(&field.id) else {
        return;
    };
    if field.ty.is_optional() {
        renderer.open(format!("if let ::core::option::Option::Some(value) = &{name} {{"));
        renderer.line("apsa::codec::Encode::encode(value, w);");
        renderer.close("}");
    } else {
        renderer.line(format!("apsa::codec::Encode::encode(&{name}, w);"));
    }
}

fn size_hint_write(renderer: &mut Renderer<'_>, field: &Field, names: &Names) {
    let Some(name) = names.get(&field.id) else {
        return;
    };
    if field.ty.is_optional() {
        renderer.open(format!("if let ::core::option::Option::Some(value) = &{name} {{"));
        renderer.line("size = size.checked_add(apsa::codec::Encode::size_hint_bytes(value)?)?;");
        renderer.close("}");
    } else {
        renderer.line(format!("size = size.checked_add(apsa::codec::Encode::size_hint_bytes(&{name})?)?;"));
    }
}

fn struct_names(ordered: &[&Field], renderer: &Renderer<'_>) -> Result<Names, BuildError> {
    let mut names = BTreeMap::new();
    for field in ordered {
        let ident = field_ident(field, renderer)?;
        names.insert(field.id, format!("self.{ident}"));
    }
    Ok(names)
}

fn union_names(fields: &[&Field], renderer: &Renderer<'_>) -> Result<Names, BuildError> {
    let mut names = BTreeMap::new();
    for field in fields {
        names.insert(field.id, field_ident(field, renderer)?);
    }
    Ok(names)
}

pub(crate) fn structure(renderer: &mut Renderer<'_>, name: &str, params: &[String], fields: &[Field]) -> Result<(), BuildError> {
    let ordered = sorted_fields(fields);
    let names = struct_names(&ordered, renderer)?;
    let used = super::data::decl_params(params).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;

    let encode_bounds: Vec<String> = params
        .iter()
        .map(|param| rust_ident(param).map(|param| format!("{param}: apsa::codec::Encode")))
        .collect::<Result<_, _>>()
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
    let encode_impl = if encode_bounds.is_empty() { String::new() } else { format!("<{}>", encode_bounds.join(", ")) };
    renderer.open(format!("impl{encode_impl} apsa::codec::Encode for {name}{used} {{"));
    renderer.open("fn encode(&self, w: &mut apsa::codec::wire::Writer) {");
    renderer.blank();
    let mask = mask_expr(&ordered, &names);
    if ordered.is_empty() {
        renderer.line(format!("w.frame({mask}, |_w| {{}});"));
    } else {
        renderer.open(format!("w.frame({mask}, |w| {{"));
        for field in &ordered {
            encode_write(renderer, field, &names);
        }
        renderer.close("});");
    }
    renderer.close("}");
    renderer.blank();
    renderer.open("fn size_hint_bytes(&self) -> ::core::option::Option<usize> {");
    let mask = mask_expr(&ordered, &names);
    renderer.line("let mut size = 0usize;");
    renderer.line(format!("let mask = {mask};"));
    renderer.open("if mask != 0 {");
    renderer.line(format!("size = size.checked_add({})?;", varint_len("mask")));
    renderer.close("}");
    for field in &ordered {
        size_hint_write(renderer, field, &names);
    }
    renderer.line("let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);");
    renderer.line(format!("size.checked_add({})", varint_len("header")));
    renderer.close("}");
    renderer.close("}");
    renderer.blank();

    let decode_bounds: Vec<String> = params
        .iter()
        .map(|param| rust_ident(param).map(|param| format!("{param}: apsa::codec::Decode<'de>")))
        .collect::<Result<_, _>>()
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
    let decode_impl =
        format!("impl<'de{}>", if decode_bounds.is_empty() { String::new() } else { format!(", {}", decode_bounds.join(", ")) });
    renderer.open(format!("{decode_impl} apsa::codec::Decode<'de> for {name}{used} {{"));
    renderer.open("fn decode(r: &mut apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, apsa::codec::Error> {");
    renderer.blank();
    if ordered.is_empty() {
        renderer.line("let _ = r.frame()?;");
        renderer.line("::core::result::Result::Ok(Self {})");
    } else {
        let mask = if optional_bits(&ordered).is_empty() { "_".to_owned() } else { "mask".to_owned() };
        renderer.line(format!("let (mut body, {mask}) = r.frame()?;"));
        renderer.line("let r = &mut body;");
        renderer.open("::core::result::Result::Ok(Self {");
        let bits = optional_bits(&ordered);
        for field in &ordered {
            let field_name = field_ident(field, renderer)?;
            let expression = decode_field(field, &bits, renderer)?;
            renderer.line(format!("{field_name}: {expression},"));
        }
        renderer.close("})");
    }
    renderer.close("}");
    renderer.close("}");
    renderer.blank();
    Ok(())
}

fn field_ident(field: &Field, renderer: &Renderer<'_>) -> Result<String, BuildError> {
    rust_ident(&field.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(field.name_span.start, reason)))
}

fn decode_field(field: &Field, bits: &[(usize, u16)], renderer: &Renderer<'_>) -> Result<String, BuildError> {
    if field.ty.is_optional() {
        let bit = bits.iter().find(|(_, id)| *id == field.id).map_or(0, |(bit, _)| *bit);
        return Ok(format!(
            "if mask & (1u64 << {bit}) != 0 {{ ::core::option::Option::Some(apsa::codec::Decode::decode(r)?) }} else {{ ::core::option::Option::None }}"
        ));
    }
    if field.default.is_some() {
        return Ok(format!("if r.is_empty() {{ {} }} else {{ apsa::codec::Decode::decode(r)? }}", default_expr(field, renderer)?));
    }
    Ok("apsa::codec::Decode::decode(r)?".to_owned())
}

pub(crate) fn default_expr(field: &Field, renderer: &Renderer<'_>) -> Result<String, BuildError> {
    let Some(default) = &field.default else {
        return Ok("::core::default::Default::default()".to_owned());
    };
    if matches!(default, DefaultValue::Default) {
        return Ok("::core::default::Default::default()".to_owned());
    }
    let ty = match &field.ty {
        Ty::Optional { inner, .. } => inner.as_ref(),
        other => other,
    };
    let expression = match (ty, default) {
        (Ty::Bool, DefaultValue::Bool(value)) => value.to_string(),
        (Ty::Str { .. }, DefaultValue::String(value)) => format!("::std::string::String::from({})", rust_string(value)),
        (Ty::F32, DefaultValue::Float(value)) => format!("{value:?}f32"),
        (Ty::F64, DefaultValue::Float(value)) => format!("{value:?}f64"),
        (Ty::F32, DefaultValue::Integer(value)) => format!("{value}.0f32"),
        (Ty::F64, DefaultValue::Integer(value)) => format!("{value}.0f64"),
        (primitive, DefaultValue::Integer(value)) => format!("{value}{}", integer_suffix(primitive)),
        (Ty::Named { .. }, DefaultValue::Enum(path)) => enum_default(renderer, path)?,
        _ => {
            return Err(BuildError::UnsupportedLayout(renderer.error(
                field.default_span.map_or(field.span.start, |span| span.start),
                format!("default `{default:?}` cannot be generated for `{ty}`"),
            )));
        }
    };
    Ok(expression)
}

fn integer_suffix(ty: &Ty) -> &'static str {
    match ty {
        Ty::U8 => "u8",
        Ty::U16 => "u16",
        Ty::U32 => "u32",
        Ty::U64 => "u64",
        Ty::I8 => "i8",
        Ty::I16 => "i16",
        Ty::I32 => "i32",
        Ty::I64 => "i64",
        _ => "",
    }
}

fn enum_default(renderer: &Renderer<'_>, path: &str) -> Result<String, BuildError> {
    let Some((enumeration, variant)) = path.rsplit_once('.') else {
        return Err(BuildError::UnsupportedLayout(renderer.error(0, format!("default `{path}` does not name an enum variant"))));
    };
    let reference = match renderer.program.resolve(renderer.module, enumeration, &[]) {
        Some(crate::resolve::Resolved::Item { module, item }) => renderer.item_ref(module, item.name())?,
        _ => return Err(BuildError::UnsupportedLayout(renderer.error(0, format!("default `{path}` does not name an enum variant")))),
    };
    let variant = rust_ident(variant).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
    Ok(format!("{reference}::{variant}"))
}

pub(crate) fn enumeration(renderer: &mut Renderer<'_>, name: &str, enumeration: &Enum) -> Result<(), BuildError> {
    let name_literal = rust_string(name);
    let unknown = backing_type(enumeration.backing);
    renderer.open(format!("impl apsa::codec::Encode for {name} {{"));
    renderer.open("fn encode(&self, w: &mut apsa::codec::wire::Writer) {");
    renderer.open("match self {");
    for variant in &enumeration.variants {
        let variant_name = rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
        renderer.line(format!("Self::{variant_name} => w.tag({}u32, false),", variant.value));
    }
    renderer.line("Self::Unknown(value) => w.tag(u32::from(*value), false),");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();
    renderer.open("fn size_hint_bytes(&self) -> ::core::option::Option<usize> {");
    renderer.open("match self {");
    for variant in &enumeration.variants {
        let variant_name = rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
        renderer.line(format!("Self::{variant_name} => ::core::option::Option::Some({}),", varint_size(u64::from(variant.value) << 1)));
    }
    renderer.line(format!("Self::Unknown(value) => ::core::option::Option::Some({}),", varint_len("u64::from(*value) << 1")));
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();

    renderer.open(format!("impl<'de> apsa::codec::Decode<'de> for {name} {{"));
    renderer.open("fn decode(r: &mut apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, apsa::codec::Error> {");
    renderer.open("match r.tag()? {");
    for variant in &enumeration.variants {
        let variant_name = rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
        renderer.line(format!("({}u32, false) => ::core::result::Result::Ok(Self::{variant_name}),", variant.value));
        renderer.line(format!(
            "({}u32, true) => ::core::result::Result::Err(apsa::codec::Error::UnexpectedPayload {{ ty: {name_literal}, index: {}u32 }}),",
            variant.value, variant.value
        ));
    }
    renderer.open("(index, has_payload) => {");
    renderer.line("if has_payload { r.skip_frame()?; }");
    renderer.line(format!(
        "::core::convert::TryFrom::try_from(index).map(Self::Unknown).map_err(|_| apsa::codec::Error::UnknownVariant {{ ty: {name_literal}, index }})"
    ));
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();
    let _ = unknown;
    Ok(())
}

pub(crate) fn union_type(renderer: &mut Renderer<'_>, name: &str, union: &Union) -> Result<(), BuildError> {
    let name_literal = rust_string(name);
    renderer.open(format!("impl apsa::codec::Encode for {name} {{"));
    renderer.open("fn encode(&self, w: &mut apsa::codec::wire::Writer) {");
    renderer.blank();
    renderer.open("match self {");
    for variant in &union.variants {
        let variant_name = rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
        let fields = sorted_fields(&variant.fields);
        let names = union_names(&fields, renderer)?;
        let pattern = pattern(&variant_name, &fields, renderer)?;
        renderer.open(format!("Self::{pattern} => {{"));
        renderer.line(format!("w.tag({}u32, true);", variant.id));
        emit_frame(renderer, &fields, &names);
        renderer.close("}");
    }
    renderer.open("Self::Unknown { id, payload } => {");
    renderer.line("w.tag(*id, !payload.is_empty());");
    renderer.line("w.bytes(&payload[..]);");
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();

    renderer.open("fn size_hint_bytes(&self) -> ::core::option::Option<usize> {");
    renderer.open("match self {");
    for variant in &union.variants {
        let variant_name = rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
        let fields = sorted_fields(&variant.fields);
        let names = union_names(&fields, renderer)?;
        let pattern = pattern(&variant_name, &fields, renderer)?;
        renderer.open(format!("Self::{pattern} => {{"));
        let mask = mask_expr(&fields, &names);
        renderer.line("let mut size = 0usize;");
        renderer.line(format!("let mask = {mask};"));
        renderer.open("if mask != 0 {");
        renderer.line(format!("size = size.checked_add({})?;", varint_len("mask")));
        renderer.close("}");
        for field in &fields {
            size_hint_write(renderer, field, &names);
        }
        renderer.line("let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);");
        renderer.line(format!("let frame = size.checked_add({})?;", varint_len("header")));
        renderer.line(format!("frame.checked_add({})", varint_size((u64::from(variant.id) << 1) | 1)));
        renderer.close("}");
    }
    renderer.open("Self::Unknown { id, payload } => {");
    renderer.line(format!("{}.checked_add(payload.len())", varint_len("(u64::from(*id) << 1) | u64::from(!payload.is_empty())")));
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();

    renderer.open(format!("impl<'de> apsa::codec::Decode<'de> for {name} {{"));
    renderer.open("fn decode(r: &mut apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, apsa::codec::Error> {");
    renderer.blank();
    renderer.open("match r.tag()? {");
    for variant in &union.variants {
        let variant_name = rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(0, reason)))?;
        let fields = sorted_fields(&variant.fields);
        let names = union_names(&fields, renderer)?;
        renderer.open(format!("({}u32, true) => {{", variant.id));
        let mask = if optional_bits(&fields).is_empty() { "_".to_owned() } else { "mask".to_owned() };
        renderer.line(format!("let (mut body, {mask}) = r.frame()?;"));
        renderer.line("let r = &mut body;");
        if fields.is_empty() {
            renderer.line(format!("::core::result::Result::Ok(Self::{variant_name} {{}})"));
        } else {
            renderer.open(format!("::core::result::Result::Ok(Self::{variant_name} {{"));
            let bits = optional_bits(&fields);
            for field in &fields {
                let field_name = field_ident(field, renderer)?;
                let expression = decode_field(field, &bits, renderer)?;
                renderer.line(format!("{field_name}: {expression},"));
            }
            renderer.close("})");
        }
        renderer.close("}");
        let _ = names;
        renderer.line(format!(
            "({}u32, false) => ::core::result::Result::Err(apsa::codec::Error::MissingPayload {{ ty: {name_literal}, index: {}u32 }}),",
            variant.id, variant.id
        ));
    }
    renderer.open("(index, has_payload) => {");
    renderer.open("if has_payload {");
    renderer.line("let raw = r.as_slice();");
    renderer.line("let _ = r.frame()?;");
    renderer.line("let consumed = raw.len() - r.as_slice().len();");
    renderer.line("::core::result::Result::Ok(Self::Unknown { id: index, payload: apsa::Bytes::copy_from_slice(&raw[..consumed]) })");
    renderer.close("} else {");
    renderer.line("::core::result::Result::Ok(Self::Unknown { id: index, payload: apsa::Bytes::new() })");
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();
    Ok(())
}

fn pattern(variant_name: &str, fields: &[&Field], renderer: &Renderer<'_>) -> Result<String, BuildError> {
    if fields.is_empty() {
        return Ok(format!("{variant_name} {{}}"));
    }
    let mut names = Vec::new();
    for field in fields {
        names.push(field_ident(field, renderer)?);
    }
    Ok(format!("{variant_name} {{ {} }}", names.join(", ")))
}

fn emit_frame(renderer: &mut Renderer<'_>, fields: &[&Field], names: &Names) {
    let mask = mask_expr(fields, names);
    if fields.is_empty() {
        renderer.line(format!("w.frame({mask}, |_w| {{}});"));
        return;
    }
    renderer.open(format!("w.frame({mask}, |w| {{"));
    for field in fields {
        encode_write(renderer, field, names);
    }
    renderer.close("});");
}

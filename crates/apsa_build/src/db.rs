use std::collections::BTreeSet;

use apsa_codec::wire::Writer;
use apsa_idl::{AnnotationKind, Bucket, DefaultValue, Field, Index, Item, Job, Queue, Table, Ty};

use crate::error::BuildError;
use crate::naming::{rust_ident, rust_string, snake_case, upper_snake};
use crate::resolve::Resolved;
use crate::rust::Renderer;
use crate::rust::codec;
use crate::rust::data::sorted_fields;

pub(crate) fn emit(renderer: &mut Renderer<'_>, latest_migration: u64) -> Result<(), BuildError> {
    let Some(host) = renderer.program.module(renderer.module) else {
        return Err(BuildError::InvalidConfig { message: "database host module is missing".to_owned() });
    };
    let tables: Vec<&Table> = host
        .schema
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Table(table) => Some(table),
            _ => None,
        })
        .collect();
    let queues: Vec<&Queue> = host
        .schema
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Queue(queue) => Some(queue),
            _ => None,
        })
        .collect();
    if tables.is_empty() && queues.is_empty() {
        return Ok(());
    }

    renderer.blank();
    renderer.open("pub mod db {");
    renderer.depth += 1;
    open_functions(renderer);
    renderer.blank();
    schema(renderer, &host.schema.namespace, latest_migration, &tables, &queues)?;
    enum_keys(renderer, &tables)?;
    for table in tables {
        renderer.blank();
        table_module(renderer, table)?;
    }
    for queue in queues {
        renderer.blank();
        queue_module(renderer, queue)?;
    }

    renderer.depth -= 1;
    renderer.close("}");
    Ok(())
}

fn open_functions(renderer: &mut Renderer<'_>) {
    renderer.open("pub fn open(path: impl ::std::convert::AsRef<::std::path::Path>) -> apsa::db::Result<apsa::db::Store> {");
    renderer.line("apsa::db::Store::open_writer(path, &SCHEMA, ::core::default::Default::default())");
    renderer.close("}");
    renderer.blank();
    renderer.open(
        "pub fn open_with(path: impl ::std::convert::AsRef<::std::path::Path>, options: apsa::db::OpenOptions) -> apsa::db::Result<apsa::db::Store> {",
    );
    renderer.line("apsa::db::Store::open_writer(path, &SCHEMA, options)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn open_reader(path: impl ::std::convert::AsRef<::std::path::Path>) -> apsa::db::Result<apsa::db::Store> {");
    renderer.line("apsa::db::Store::open_reader(path, &SCHEMA, ::core::default::Default::default())");
    renderer.close("}");
    renderer.blank();
    renderer.open(
        "pub fn open_reader_with(path: impl ::std::convert::AsRef<::std::path::Path>, options: apsa::db::OpenOptions) -> apsa::db::Result<apsa::db::Store> {",
    );
    renderer.line("apsa::db::Store::open_reader(path, &SCHEMA, options)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn migrator() -> apsa::db::Migrator {");
    renderer.line("crate::migrations::migrator()");
    renderer.close("}");
}

fn schema(renderer: &mut Renderer<'_>, name: &str, latest_migration: u64, tables: &[&Table], queues: &[&Queue]) -> Result<(), BuildError> {
    renderer.open("pub const SCHEMA: apsa::db::SchemaDescriptor = apsa::db::SchemaDescriptor {");
    renderer.line(format!("name: {},", rust_string(name)));
    renderer.line("format_version: apsa::db::STORE_FORMAT_VERSION,");
    renderer.line(format!("latest_migration: {latest_migration},"));
    if tables.is_empty() {
        renderer.line("tables: &[],");
    } else {
        renderer.line("tables: &[");
        renderer.indent += 1;
        for table in tables {
            let module = rust_ident(&snake_case(&table.name))
                .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(table.name_span.start, reason)))?;
            renderer.line(format!("{module}::TABLE,"));
        }
        renderer.indent -= 1;
        renderer.line("],");
    }
    if queues.is_empty() {
        renderer.line("queues: &[],");
    } else {
        renderer.line("queues: &[");
        renderer.indent += 1;
        for queue in queues {
            let module = rust_ident(&snake_case(&queue.name))
                .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(queue.name_span.start, reason)))?;
            renderer.line(format!("{module}::QUEUE,"));
        }
        renderer.indent -= 1;
        renderer.line("],");
    }
    renderer.close("};");
    Ok(())
}

fn enum_keys(renderer: &mut Renderer<'_>, tables: &[&Table]) -> Result<(), BuildError> {
    let mut enums = std::collections::BTreeMap::new();
    for table in tables {
        for field in &table.fields {
            if field.name == table.primary_key {
                collect_enum(renderer, &field.ty, &mut enums)?;
            }
        }
        for index in &table.indexes {
            for key in &index.keys {
                if let Some(field) = table.fields.iter().find(|field| field.name == key.field) {
                    collect_enum(renderer, &field.ty, &mut enums)?;
                }
            }
        }
        for bucket in &table.buckets {
            if let Some(field) = table.fields.iter().find(|field| field.name == bucket.key) {
                collect_enum(renderer, &field.ty, &mut enums)?;
            }
        }
    }
    for (path, variants) in enums {
        renderer.blank();
        renderer.open(format!("impl apsa::db::KeyPart for {path} {{"));
        renderer.open("fn encode_key(&self, out: &mut ::std::vec::Vec<u8>) {");
        renderer.open("let value: u32 = match self {");
        for (name, value) in variants {
            renderer.line(format!("Self::{name} => {value},"));
        }
        renderer.line("Self::Unknown(value) => u32::from(*value),");
        renderer.close("};");
        renderer.line("out.extend_from_slice(&value.to_be_bytes());");
        renderer.close("}");
        renderer.close("}");
    }
    Ok(())
}

fn collect_enum(
    renderer: &Renderer<'_>,
    ty: &Ty,
    enums: &mut std::collections::BTreeMap<String, Vec<(String, u32)>>,
) -> Result<(), BuildError> {
    match ty {
        Ty::Named { name, .. } => {
            if let Some(Resolved::Item { item: Item::Enum(enumeration), .. }) = renderer.program.resolve(renderer.module, name, &[]) {
                let variants = enumeration
                    .variants
                    .iter()
                    .filter_map(|variant| rust_ident(&variant.name).ok().map(|name| (name, variant.value)))
                    .collect();
                enums.entry(renderer.ty(ty, &[])?).or_insert(variants);
            }
        }
        Ty::Optional { inner, .. } | Ty::List(inner) => collect_enum(renderer, inner, enums)?,
        Ty::Vec { item, .. } => collect_enum(renderer, item, enums)?,
        _ => {}
    }
    Ok(())
}

fn table_module(renderer: &mut Renderer<'_>, table: &Table) -> Result<(), BuildError> {
    let module_name = rust_ident(&snake_case(&table.name))
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(table.name_span.start, reason)))?;
    renderer.open(format!("pub mod {module_name} {{"));
    renderer.depth += 1;

    let primary = primary_key(table, renderer)?;
    renderer.open("pub const TABLE: apsa::db::TableDescriptor = apsa::db::TableDescriptor {");
    renderer.line(format!("name: {},", rust_string(&table.name)));
    renderer.line(format!("primary_key: {},", primary.id));
    renderer.line("fields: &[");
    renderer.indent += 1;
    for field in sorted_fields(&table.fields) {
        let kind_ty = match &field.ty {
            Ty::Optional { inner, .. } => inner.as_ref(),
            other => other,
        };
        let kind = kind_expr(renderer, kind_ty)?;
        let default = match default_bytes(renderer, field)? {
            Some(bytes) => format!("::core::option::Option::Some(&[{}])", bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(", ")),
            None => "::core::option::Option::None".to_owned(),
        };
        renderer.line(format!(
            "apsa::db::FieldDescriptor {{ id: {}, name: {}, kind: {kind}, is_optional: {}, default: {default} }},",
            field.id,
            rust_string(&field.name),
            field.ty.is_optional(),
        ));
    }
    renderer.indent -= 1;
    renderer.line("],");
    renderer.line("indexes: INDEXES,");
    renderer.line("buckets: BUCKETS,");
    renderer.line("references: REFERENCES,");
    renderer.close("};");
    renderer.blank();

    renderer.line("pub const INDEXES: &[apsa::db::IndexDescriptor] = &[");
    renderer.indent += 1;
    for index in &table.indexes {
        renderer.open("apsa::db::IndexDescriptor {");
        renderer.line(format!("name: {},", rust_string(&index.name)));
        renderer.line("keys: &[");
        renderer.indent += 1;
        for key in &index.keys {
            renderer.line(format!(
                "apsa::db::IndexKeyDescriptor {{ field: {}, is_multi: {} }},",
                field_id(table, &key.field, key.span.start, renderer)?,
                key.is_multi
            ));
        }
        renderer.indent -= 1;
        renderer.line("],");
        renderer.line(format!("is_unique: {},", index.is_unique));
        renderer.close("},");
    }
    renderer.indent -= 1;
    renderer.line("];");
    renderer.blank();
    renderer.line("pub const BUCKETS: &[apsa::db::BucketDescriptor] = &[");
    renderer.indent += 1;
    for bucket in &table.buckets {
        renderer.line(format!(
            "apsa::db::BucketDescriptor {{ name: {}, key: {}, max_bytes: {} }},",
            rust_string(&bucket.name),
            field_id(table, &bucket.key, bucket.key_span.start, renderer)?,
            option_literal(bucket.max_bytes)
        ));
    }
    renderer.indent -= 1;
    renderer.line("];");
    renderer.blank();
    renderer.line("pub const REFERENCES: &[apsa::db::ReferenceDescriptor] = &[");
    renderer.indent += 1;
    for reference in &table.references {
        renderer.line(format!(
            "apsa::db::ReferenceDescriptor {{ field: {}, table: {}, key: {}, cascade: {} }},",
            field_id(table, &reference.field, reference.field_span.start, renderer)?,
            rust_string(&reference.table),
            rust_string(&reference.key),
            reference.is_cascade
        ));
    }
    renderer.indent -= 1;
    renderer.line("];");
    renderer.blank();

    data(renderer, "Row", &table.fields, &["Debug", "Clone", "PartialEq"])?;
    renderer.blank();
    let new_row = new_row_fields(table);
    data(renderer, "NewRow", &new_row, &["Debug", "Clone", "PartialEq"])?;
    renderer.blank();
    let patch = patch_fields(table);
    data(renderer, "Patch", &patch, &["Debug", "Clone", "PartialEq", "Default"])?;
    renderer.blank();

    table_impl(renderer, table, primary, &new_row)?;
    renderer.blank();

    let key = key_param(renderer, &primary.ty)?;
    renderer.open(format!("pub fn get(reader: &impl apsa::db::Reader, key: {key}) -> apsa::db::Result<::core::option::Option<Row>> {{"));
    renderer.line("apsa::db::get(reader, &TABLE, key)");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("pub fn exists(reader: &impl apsa::db::Reader, key: {key}) -> apsa::db::Result<bool> {{"));
    renderer.line("apsa::db::exists(reader, &TABLE, key)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn count(reader: &impl apsa::db::Reader) -> apsa::db::Result<u64> {");
    renderer.line("apsa::db::count(reader, &TABLE)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn all(reader: &impl apsa::db::Reader) -> apsa::db::Result<apsa::db::Cursor<'_, Row>> {");
    renderer.line("apsa::db::all(reader, &TABLE)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn insert(tx: &mut apsa::db::WriteTx<'_>, row: NewRow) -> apsa::db::Result<Row> {");
    renderer.line("apsa::db::insert(tx, &TABLE, row)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn upsert(tx: &mut apsa::db::WriteTx<'_>, row: &Row) -> apsa::db::Result<()> {");
    renderer.line("apsa::db::upsert(tx, &TABLE, row)");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("pub fn patch(tx: &mut apsa::db::WriteTx<'_>, key: {key}, patch: Patch) -> apsa::db::Result<Row> {{"));
    renderer.line("apsa::db::patch(tx, &TABLE, key, patch)");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("pub fn delete(tx: &mut apsa::db::WriteTx<'_>, key: {key}) -> apsa::db::Result<apsa::db::Deleted> {{"));
    renderer.line("apsa::db::delete(tx, &TABLE, key)");
    renderer.close("}");

    let mut used: BTreeSet<String> =
        ["get", "exists", "count", "all", "insert", "upsert", "patch", "delete"].into_iter().map(str::to_owned).collect();
    for (position, index) in table.indexes.iter().enumerate() {
        renderer.blank();
        index_accessor(renderer, table, index, position, &mut used)?;
    }
    for bucket in &table.buckets {
        renderer.blank();
        bucket_module(renderer, table, bucket, &mut used)?;
    }

    renderer.depth -= 1;
    renderer.close("}");
    Ok(())
}

fn table_impl(renderer: &mut Renderer<'_>, table: &Table, primary: &Field, new_row: &[Field]) -> Result<(), BuildError> {
    let key_ty = renderer.ty(&primary.ty, &[])?;
    renderer.open("impl apsa::db::Table for Row {");
    renderer.line("type NewRow = NewRow;");
    renderer.line("type Patch = Patch;");
    renderer.line(format!("type Key = {key_ty};"));
    renderer.blank();
    renderer.line("const DESCRIPTOR: apsa::db::TableDescriptor = TABLE;");
    renderer.blank();
    renderer.open("fn key(&self) -> Self::Key {");
    renderer.line(key_expression(primary, renderer)?);
    renderer.close("}");
    renderer.blank();
    renderer.open("fn from_new(row: NewRow) -> Self {");
    renderer.open("Self {");
    for field in sorted_fields(&table.fields) {
        let name = field_ident(field, renderer)?;
        if new_row.iter().any(|candidate| candidate.id == field.id) {
            renderer.line(format!("{name}: row.{name},"));
        } else if field.ty.is_optional() {
            renderer.line(format!("{name}: ::core::option::Option::None,"));
        } else {
            renderer.line(format!("{name}: {},", codec::default_expr(field, renderer)?));
        }
    }
    renderer.close("}");
    renderer.close("}");
    renderer.blank();
    renderer.open("fn apply_patch(&mut self, patch: Patch) -> apsa::db::Result<()> {");
    for field in sorted_fields(&table.fields) {
        if field.name == table.primary_key {
            continue;
        }
        let name = field_ident(field, renderer)?;
        renderer.line(format!("if let ::core::option::Option::Some(value) = patch.{name} {{"));
        renderer.indent += 1;
        renderer.line(format!("self.{name} = value;"));
        renderer.indent -= 1;
        renderer.line("}");
    }
    renderer.line("::core::result::Result::Ok(())");
    renderer.close("}");
    renderer.blank();
    renderer.open("fn index_entries(&self) -> apsa::db::Result<::std::vec::Vec<apsa::db::IndexEntry>> {");
    renderer.line("apsa::db::index_entries(self, &TABLE)");
    renderer.close("}");
    renderer.blank();
    renderer.open("fn reference_entries(&self) -> apsa::db::Result<::std::vec::Vec<apsa::db::ReferenceEntry>> {");
    renderer.line("apsa::db::reference_entries(self, &TABLE)");
    renderer.close("}");
    renderer.close("}");
    Ok(())
}

fn key_expression(primary: &Field, renderer: &Renderer<'_>) -> Result<String, BuildError> {
    let name = field_ident(primary, renderer)?;
    if is_copy(&primary.ty) { Ok(format!("self.{name}")) } else { Ok(format!("self.{name}.clone()")) }
}

fn is_copy(ty: &Ty) -> bool {
    match ty {
        Ty::Bool
        | Ty::U8
        | Ty::U16
        | Ty::U32
        | Ty::U64
        | Ty::I8
        | Ty::I16
        | Ty::I32
        | Ty::I64
        | Ty::F32
        | Ty::F64
        | Ty::Uuid
        | Ty::Time => true,
        Ty::Optional { inner, .. } => is_copy(inner),
        Ty::List(_) | Ty::Vec { .. } | Ty::Map { .. } | Ty::Str { .. } | Ty::Bytes | Ty::Named { .. } => false,
    }
}

fn data(renderer: &mut Renderer<'_>, name: &str, fields: &[Field], derives: &[&str]) -> Result<(), BuildError> {
    let ordered = sorted_fields(fields);
    renderer.line(format!("#[derive({})]", derives.join(", ")));
    if ordered.is_empty() {
        renderer.line(format!("pub struct {name} {{}}"));
    } else {
        renderer.open(format!("pub struct {name} {{"));
        for field in &ordered {
            let field_name =
                rust_ident(&field.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(field.name_span.start, reason)))?;
            let ty = renderer.ty(&field.ty, &[])?;
            renderer.line(format!("pub {field_name}: {ty},"));
        }
        renderer.close("}");
    }
    renderer.blank();
    codec::structure(renderer, name, &[], fields)?;
    Ok(())
}

fn new_row_fields(table: &Table) -> Vec<Field> {
    table
        .fields
        .iter()
        .filter(|field| {
            field.default.is_none() && !field.ty.is_optional() && !matches!(field.ty, Ty::List(_) | Ty::Vec { .. } | Ty::Map { .. })
        })
        .cloned()
        .collect()
}

fn patch_fields(table: &Table) -> Vec<Field> {
    table
        .fields
        .iter()
        .filter(|field| field.name != table.primary_key)
        .map(|field| {
            let mut patch = field.clone();
            patch.ty = Ty::Optional { inner: Box::new(field.ty.clone()), span: field.ty_span };
            patch.default = None;
            patch
        })
        .collect()
}

fn primary_key<'a>(table: &'a Table, renderer: &Renderer<'_>) -> Result<&'a Field, BuildError> {
    table
        .fields
        .iter()
        .find(|field| field.name == table.primary_key)
        .ok_or_else(|| BuildError::UnsupportedLayout(renderer.error(table.primary_key_span.start, "primary key field is missing")))
}

fn field_id(table: &Table, name: &str, offset: usize, renderer: &Renderer<'_>) -> Result<u32, BuildError> {
    table
        .fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| u32::from(field.id))
        .ok_or_else(|| BuildError::UnsupportedLayout(renderer.error(offset, format!("field `{name}` is missing"))))
}

fn field_ident(field: &Field, renderer: &Renderer<'_>) -> Result<String, BuildError> {
    rust_ident(&field.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(field.name_span.start, reason)))
}

fn option_literal<T: std::fmt::Display>(value: Option<T>) -> String {
    match value {
        Some(value) => format!("::core::option::Option::Some({value})"),
        None => "::core::option::Option::None".to_owned(),
    }
}

fn key_param(renderer: &Renderer<'_>, ty: &Ty) -> Result<String, BuildError> {
    match ty {
        Ty::Str { .. } => Ok("&str".to_owned()),
        Ty::Optional { inner, .. } => key_param(renderer, inner),
        other => Ok(format!("&{}", renderer.ty(other, &[])?)),
    }
}

fn kind_expr(renderer: &Renderer<'_>, ty: &Ty) -> Result<String, BuildError> {
    Ok(match ty {
        Ty::Bool => "apsa::db::FieldKind::Bool".to_owned(),
        Ty::U8 => "apsa::db::FieldKind::U8".to_owned(),
        Ty::U16 => "apsa::db::FieldKind::U16".to_owned(),
        Ty::U32 => "apsa::db::FieldKind::U32".to_owned(),
        Ty::U64 => "apsa::db::FieldKind::U64".to_owned(),
        Ty::I8 => "apsa::db::FieldKind::I8".to_owned(),
        Ty::I16 => "apsa::db::FieldKind::I16".to_owned(),
        Ty::I32 => "apsa::db::FieldKind::I32".to_owned(),
        Ty::I64 => "apsa::db::FieldKind::I64".to_owned(),
        Ty::F32 => "apsa::db::FieldKind::F32".to_owned(),
        Ty::F64 => "apsa::db::FieldKind::F64".to_owned(),
        Ty::Uuid => "apsa::db::FieldKind::Uuid".to_owned(),
        Ty::Time => "apsa::db::FieldKind::Time".to_owned(),
        Ty::Bytes => "apsa::db::FieldKind::Bytes".to_owned(),
        Ty::Str { .. } => "apsa::db::FieldKind::Str".to_owned(),
        Ty::List(inner) => format!("apsa::db::FieldKind::List(&{})", kind_expr(renderer, inner)?),
        Ty::Vec { item, .. } => format!("apsa::db::FieldKind::Vec(&{})", kind_expr(renderer, item)?),
        Ty::Map { key, value } => format!("apsa::db::FieldKind::Map(&{}, &{})", kind_expr(renderer, key)?, kind_expr(renderer, value)?),
        Ty::Optional { inner, .. } => format!("apsa::db::FieldKind::Optional(&{})", kind_expr(renderer, inner)?),
        Ty::Named { name, .. } => match renderer.program.resolve(renderer.module, name, &[]) {
            Some(Resolved::Item { item: Item::Enum(_), .. }) => "apsa::db::FieldKind::Enum".to_owned(),
            _ => "apsa::db::FieldKind::Struct".to_owned(),
        },
    })
}

fn default_bytes(renderer: &Renderer<'_>, field: &Field) -> Result<Option<Vec<u8>>, BuildError> {
    if field.ty.is_optional() {
        return Ok(None);
    }
    let Some(default) = &field.default else {
        return Ok(None);
    };
    let mut writer = Writer::new();
    match (&field.ty, default) {
        (Ty::Bool, DefaultValue::Bool(value)) => writer.byte(u8::from(*value)),
        (Ty::U8, DefaultValue::Integer(value)) => writer.byte(*value as u8),
        (Ty::U16 | Ty::U32 | Ty::U64, DefaultValue::Integer(value)) => writer.varint(*value as u64),
        (Ty::I8, DefaultValue::Integer(value)) => writer.byte(*value as i8 as u8),
        (Ty::I16 | Ty::I32 | Ty::I64, DefaultValue::Integer(value)) => writer.zigzag(*value),
        (Ty::F32, DefaultValue::Float(value)) => writer.bytes(&(*value as f32).to_le_bytes()),
        (Ty::F64, DefaultValue::Float(value)) => writer.bytes(&value.to_le_bytes()),
        (Ty::F32, DefaultValue::Integer(value)) => writer.bytes(&(*value as f32).to_le_bytes()),
        (Ty::F64, DefaultValue::Integer(value)) => writer.bytes(&(*value as f64).to_le_bytes()),
        (Ty::Str { .. }, DefaultValue::String(value)) => writer.len_prefixed(value.as_bytes()),
        (Ty::Named { name, .. }, DefaultValue::Enum(path)) => {
            let Some(value) = enum_variant_value(renderer, name, path) else {
                return Err(BuildError::UnsupportedLayout(
                    renderer
                        .error(field.default_span.map_or(field.span.start, |span| span.start), format!("`{path}` is not an enum variant")),
                ));
            };
            writer.tag(value, false);
        }
        (ty, DefaultValue::Default) => match default_shape(ty) {
            Some(bytes) => writer.bytes(&bytes),
            None => {
                return Err(BuildError::UnsupportedLayout(renderer.error(
                    field.default_span.map_or(field.span.start, |span| span.start),
                    format!("default `default` cannot be encoded for `{ty}`"),
                )));
            }
        },
        (ty, default) => {
            return Err(BuildError::UnsupportedLayout(renderer.error(
                field.default_span.map_or(field.span.start, |span| span.start),
                format!("default `{default:?}` cannot be encoded for `{ty}`"),
            )));
        }
    }
    Ok(Some(writer.into_vec()))
}

fn default_shape(ty: &Ty) -> Option<Vec<u8>> {
    Some(match ty {
        Ty::Bool | Ty::U8 | Ty::I8 => vec![0],
        Ty::U16 | Ty::U32 | Ty::U64 | Ty::Time | Ty::Str { .. } | Ty::Bytes | Ty::List(_) | Ty::Vec { .. } | Ty::Map { .. } => vec![0],
        Ty::I16 | Ty::I32 | Ty::I64 => vec![0],
        Ty::F32 => 0f32.to_le_bytes().to_vec(),
        Ty::F64 => 0f64.to_le_bytes().to_vec(),
        Ty::Uuid => vec![0; 16],
        Ty::Optional { .. } | Ty::Named { .. } => return None,
    })
}

fn enum_variant_value(renderer: &Renderer<'_>, name: &str, path: &str) -> Option<u32> {
    let (enumeration, variant) = path.rsplit_once('.')?;
    if enumeration != name {
        return None;
    }
    let Some(Resolved::Item { item: Item::Enum(enumeration), .. }) = renderer.program.resolve(renderer.module, name, &[]) else {
        return None;
    };
    enumeration.variants.iter().find(|candidate| candidate.name == variant).map(|candidate| candidate.value)
}

fn index_accessor(
    renderer: &mut Renderer<'_>,
    table: &Table,
    index: &Index,
    position: usize,
    used: &mut BTreeSet<String>,
) -> Result<(), BuildError> {
    let name = rust_ident(&snake_case(&index.name))
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(index.name_span.start, reason)))?;
    if !used.insert(name.clone()) {
        return Err(BuildError::InvalidIdentifier(renderer.error(
            index.name_span.start,
            format!("index `{}` generates a function that collides with another generated name", index.name),
        )));
    }
    let keys: Vec<&apsa_idl::IndexKey> =
        if index.is_unique { index.keys.iter().collect() } else { index.keys.iter().take(index.keys.len().saturating_sub(1)).collect() };
    let mut arguments = if index.is_unique {
        vec!["reader: &impl apsa::db::Reader".to_owned()]
    } else {
        vec!["reader: &'a impl apsa::db::Reader".to_owned()]
    };
    let mut values = Vec::new();
    for key in &keys {
        let field = table.fields.iter().find(|field| field.name == key.field).ok_or_else(|| {
            BuildError::UnsupportedLayout(renderer.error(key.span.start, format!("index `{}` names an unknown field", index.name)))
        })?;
        let ty = index_key_ty(&field.ty, key.is_multi);
        let argument =
            rust_ident(&field.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(field.name_span.start, reason)))?;
        let rendered = key_param(renderer, &ty)?;
        arguments.push(format!("{argument}: {rendered}"));
        values.push(argument);
    }
    let tuple = if values.is_empty() {
        "()".to_owned()
    } else {
        let mut rendered = values.clone();
        if values.len() == 1 {
            rendered.push(String::new());
        }
        format!("({})", rendered.join(", "))
    };
    let result = if index.is_unique { "::core::option::Option<Row>".to_owned() } else { "apsa::db::Cursor<'a, Row>".to_owned() };
    let operation = if index.is_unique { "find_one" } else { "find" };
    let generics = if index.is_unique { "" } else { "<'a>" };
    renderer.open(format!("pub fn {name}{generics}({}) -> apsa::db::Result<{result}> {{", arguments.join(", ")));
    renderer.line(format!("apsa::db::{operation}(reader, &TABLE, &INDEXES[{position}], &{tuple})"));
    renderer.close("}");
    Ok(())
}

fn index_key_ty(ty: &Ty, is_multi: bool) -> Ty {
    if !is_multi {
        return ty.clone();
    }
    match ty {
        Ty::List(item) => item.as_ref().clone(),
        Ty::Vec { item, .. } => item.as_ref().clone(),
        other => other.clone(),
    }
}

fn bucket_module(renderer: &mut Renderer<'_>, table: &Table, bucket: &Bucket, used: &mut BTreeSet<String>) -> Result<(), BuildError> {
    let name = rust_ident(&snake_case(&bucket.name))
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(bucket.name_span.start, reason)))?;
    if !used.insert(name.clone()) {
        return Err(BuildError::InvalidIdentifier(renderer.error(
            bucket.name_span.start,
            format!("bucket `{}` generates a module that collides with another generated name", bucket.name),
        )));
    }
    let field = table.fields.iter().find(|field| field.name == bucket.key).ok_or_else(|| {
        BuildError::UnsupportedLayout(renderer.error(bucket.key_span.start, format!("bucket `{}` names an unknown field", bucket.name)))
    })?;
    let key = key_param(renderer, &field.ty)?;
    renderer.open(format!("pub mod {name} {{"));
    renderer.depth += 1;
    renderer.line(format!(
        "pub const BUCKET: apsa::db::BucketDescriptor = apsa::db::BucketDescriptor {{ name: {}, key: {}, max_bytes: {} }};",
        rust_string(&bucket.name),
        field.id,
        option_literal(bucket.max_bytes)
    ));
    renderer.blank();
    renderer.open(format!(
        "pub fn get(reader: &impl apsa::db::Reader, key: {key}) -> apsa::db::Result<::core::option::Option<::std::vec::Vec<u8>>> {{"
    ));
    renderer.line("apsa::db::bucket_get(reader, &super::TABLE, &BUCKET, key)");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("pub fn put(tx: &mut apsa::db::WriteTx<'_>, key: {key}, bytes: &[u8]) -> apsa::db::Result<()> {{"));
    renderer.line("apsa::db::bucket_put(tx, &super::TABLE, &BUCKET, key, bytes)");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("pub fn delete(tx: &mut apsa::db::WriteTx<'_>, key: {key}) -> apsa::db::Result<bool> {{"));
    renderer.line("apsa::db::bucket_delete(tx, &super::TABLE, &BUCKET, key)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn count(reader: &impl apsa::db::Reader) -> apsa::db::Result<u64> {");
    renderer.line("apsa::db::bucket_count(reader, &super::TABLE, &BUCKET)");
    renderer.close("}");
    renderer.depth -= 1;
    renderer.close("}");
    Ok(())
}

fn queue_module(renderer: &mut Renderer<'_>, queue: &Queue) -> Result<(), BuildError> {
    let module_name = rust_ident(&snake_case(&queue.name))
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(queue.name_span.start, reason)))?;
    renderer.open(format!("pub mod {module_name} {{"));
    renderer.depth += 1;

    let mut jobs: Vec<&Job> = queue.jobs.iter().collect();
    jobs.sort_by_key(|job| job.ordinal);
    for job in &jobs {
        let constant = upper_snake(&job.name);
        let dedup = dedup_field(job, renderer)?;
        renderer.line(format!(
            "pub const {constant}: apsa::db::JobDescriptor = apsa::db::JobDescriptor {{ queue: {}, job: {}, ordinal: {}, priority: apsa::db::Priority::Normal, lease_ms: {}, max_retries: {}, backoff_ms: 1_000, max_backoff_ms: 3_600_000, dedup_field: {} }};",
            rust_string(&queue.name),
            rust_string(&job.name),
            job.ordinal,
            lease_ms(job),
            retries(job),
            option_literal(dedup)
        ));
        renderer.blank();
    }

    renderer.line("pub const QUEUE: apsa::db::QueueDescriptor = apsa::db::QueueDescriptor {");
    renderer.indent += 1;
    renderer.line(format!("name: {},", rust_string(&queue.name)));
    renderer.line("jobs: &[");
    renderer.indent += 1;
    for job in &jobs {
        renderer.line(format!("{},", upper_snake(&job.name)));
    }
    renderer.indent -= 1;
    renderer.line("],");
    renderer.indent -= 1;
    renderer.line("};");
    renderer.blank();

    for job in &jobs {
        data(renderer, &job.name, &job.fields, &["Debug", "Clone", "PartialEq"])?;
        renderer.blank();
        let job_name =
            rust_ident(&job.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        let constant = upper_snake(&job.name);
        renderer.open(format!("impl apsa::db::Job for {job_name} {{"));
        renderer.line(format!("const DESCRIPTOR: apsa::db::JobDescriptor = {constant};"));
        renderer.blank();
        renderer.open("fn dedup_key(&self) -> ::core::option::Option<::std::vec::Vec<u8>> {");
        match dedup_field(job, renderer)? {
            Some(field) => {
                let field = job.fields.iter().find(|candidate| u32::from(candidate.id) == field).ok_or_else(|| {
                    BuildError::UnsupportedLayout(
                        renderer.error(job.name_span.start, format!("job `{}` has an invalid dedup field", job.name)),
                    )
                })?;
                let name = field_ident(field, renderer)?;
                renderer.line(format!("::core::option::Option::Some(apsa::codec::to_vec(&self.{name}))"));
            }
            None => renderer.line("::core::option::Option::None"),
        }
        renderer.close("}");
        renderer.close("}");
        renderer.blank();
    }

    for job in &jobs {
        let job_name =
            rust_ident(&job.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        let function = rust_ident(&snake_case(&job.name))
            .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        renderer.open(format!(
            "pub fn {function}(tx: &mut apsa::db::WriteTx<'_>, job: {job_name}) -> apsa::db::Result<apsa::db::PushOutcome> {{"
        ));
        renderer.line("apsa::db::push(tx, job)");
        renderer.close("}");
        renderer.blank();
        renderer.open(format!(
            "pub fn {function}_with(tx: &mut apsa::db::WriteTx<'_>, job: {job_name}, options: apsa::db::PushOptions) -> apsa::db::Result<apsa::db::PushOutcome> {{"
        ));
        renderer.line("apsa::db::push_with(tx, job, options)");
        renderer.close("}");
        renderer.blank();
    }

    renderer.open("pub fn health(reader: &impl apsa::db::Reader) -> apsa::db::Result<apsa::db::QueueHealth> {");
    renderer.line(format!("apsa::db::queue_health(reader, {})", rust_string(&queue.name)));
    renderer.close("}");
    renderer.blank();

    let trait_name = format!("{}Worker", upper_camel(&queue.name));
    renderer.open(format!("pub trait {trait_name}: ::core::marker::Send + ::core::marker::Sync + 'static {{"));
    for job in &jobs {
        let job_name =
            rust_ident(&job.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        let method = rust_ident(&snake_case(&job.name))
            .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        renderer.line(format!(
            "fn {method}(&self, cx: &apsa::db::JobCx, job: {job_name}) -> impl ::core::future::Future<Output = apsa::db::JobResult> + ::core::marker::Send;"
        ));
    }
    renderer.close("}");
    renderer.blank();

    let runner_name = format!("{}Runner", upper_camel(&queue.name));
    renderer.open(format!("pub struct {runner_name}<W> {{"));
    renderer.line("worker: W,");
    renderer.line("concurrency: usize,");
    renderer.line("poll_interval_ms: u64,");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("impl<W: {trait_name}> {runner_name}<W> {{"));
    renderer.open("pub fn new(worker: W) -> Self {");
    renderer.line("Self { worker, concurrency: 1, poll_interval_ms: 1_000 }");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn concurrency(mut self, max_concurrent: usize) -> Self {");
    renderer.line("self.concurrency = max_concurrent;");
    renderer.line("self");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn poll_interval_ms(mut self, interval_ms: u64) -> Self {");
    renderer.line("self.poll_interval_ms = interval_ms;");
    renderer.line("self");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();

    renderer.open(format!("impl<W: {trait_name}> apsa::db::Worker for {runner_name}<W> {{"));
    renderer.open(
        "fn run(self, store: apsa::db::Store, executor: ::std::sync::Arc<apsa::db::Executor<'static>>, shutdown: apsa::db::Shutdown) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = ()> + ::core::marker::Send>> {",
    );
    renderer.line("let dispatch = Dispatch { worker: self.worker };");
    renderer.line(
        "let runner = apsa::db::QueueRunner::new(&QUEUE, dispatch).concurrency(self.concurrency).poll_interval_ms(self.poll_interval_ms);",
    );
    renderer.line("::std::boxed::Box::pin(apsa::db::Worker::run(runner, store, executor, shutdown))");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();

    renderer.open("struct Dispatch<W> {");
    renderer.line("worker: W,");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("impl<W: {trait_name}> apsa::db::QueueWorker for Dispatch<W> {{"));
    renderer.open(
        "fn dispatch(&self, cx: apsa::db::JobCx, ordinal: u16, payload: apsa::db::QueuePayload) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = apsa::db::JobResult> + ::core::marker::Send + '_>> {",
    );
    renderer.open("::std::boxed::Box::pin(async move {");
    renderer.open("match ordinal {");
    for job in &jobs {
        let job_name =
            rust_ident(&job.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        let method = rust_ident(&snake_case(&job.name))
            .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        renderer.open(format!("{}u16 => {{", job.ordinal));
        renderer.open(format!("let job: {job_name} = match apsa::codec::from_slice(&payload) {{"));
        renderer.line("::core::result::Result::Ok(job) => job,");
        renderer.line("::core::result::Result::Err(error) => {");
        renderer.indent += 1;
        renderer
            .line("return ::core::result::Result::Err(apsa::db::JobError::Fatal { reason: ::std::string::ToString::to_string(&error) });");
        renderer.indent -= 1;
        renderer.line("}");
        renderer.close("};");
        renderer.line(format!("self.worker.{method}(&cx, job).await"));
        renderer.close("}");
    }
    renderer.open("other => {");
    renderer.line("::core::result::Result::Err(apsa::db::JobError::Fatal { reason: ::std::format!(\"unknown job ordinal {other}\") })");
    renderer.close("}");
    renderer.close("}");
    renderer.close("})");
    renderer.close("}");
    renderer.close("}");

    renderer.depth -= 1;
    renderer.close("}");
    Ok(())
}

fn dedup_field(job: &Job, renderer: &Renderer<'_>) -> Result<Option<u32>, BuildError> {
    let Some(field) = job.annotations.iter().find_map(|annotation| match &annotation.kind {
        AnnotationKind::Dedup { field } => Some(field),
        _ => None,
    }) else {
        return Ok(None);
    };
    let Some(found) = job.fields.iter().find(|candidate| candidate.name == *field) else {
        return Err(BuildError::UnsupportedLayout(
            renderer.error(job.name_span.start, format!("job `{}` declares an unknown dedup field `{field}`", job.name)),
        ));
    };
    Ok(Some(u32::from(found.id)))
}

fn lease_ms(job: &Job) -> u64 {
    job.annotations
        .iter()
        .find_map(|annotation| match annotation.kind {
            AnnotationKind::Lease { lease_ms } => Some(lease_ms),
            _ => None,
        })
        .unwrap_or(60_000)
}

fn retries(job: &Job) -> u32 {
    job.annotations
        .iter()
        .find_map(|annotation| match annotation.kind {
            AnnotationKind::Retries { max_retries } => Some(max_retries),
            _ => None,
        })
        .unwrap_or(3)
}

fn upper_camel(name: &str) -> String {
    let mut out = String::new();
    for part in name.split(|character: char| !character.is_ascii_alphanumeric()) {
        let mut characters = part.chars();
        if let Some(first) = characters.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(characters);
        }
    }
    out
}

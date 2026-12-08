use std::collections::BTreeSet;

use apsa_idl::{AnnotationKind, Bucket, Field, Index, Item, Job, Queue, Table, Ty};

use crate::error::BuildError;
use crate::naming::{rust_ident, rust_string, snake_case, upper_snake};

use crate::rust::Renderer;
use crate::rust::codec;
use crate::rust::data::sorted_fields;

pub(crate) fn emit(renderer: &mut Renderer<'_>) -> Result<(), BuildError> {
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
    descriptors(renderer);
    renderer.blank();
    renderer.open("pub fn open(path: impl ::std::convert::AsRef<::std::path::Path>) -> apsa::db::Result<apsa::db::Store> {");
    renderer.line("apsa::db::Store::open_writer(path, ::core::default::Default::default())");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn open_with(path: impl ::std::convert::AsRef<::std::path::Path>, options: apsa::db::OpenOptions) -> apsa::db::Result<apsa::db::Store> {");
    renderer.line("apsa::db::Store::open_writer(path, options)");
    renderer.close("}");
    renderer.blank();
    renderer.open("pub fn migrator() -> apsa::db::Migrator {");
    renderer.line("crate::migrations::migrator()");
    renderer.close("}");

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

fn descriptors(renderer: &mut Renderer<'_>) {
    renderer.line("#[derive(Clone, Copy, Debug, PartialEq, Eq)]");
    renderer.open("pub struct TableDescriptor {");
    renderer.line("pub name: &'static str,");
    renderer.line("pub primary_key: &'static str,");
    renderer.close("}");
    renderer.blank();
    renderer.line("#[derive(Clone, Copy, Debug, PartialEq, Eq)]");
    renderer.open("pub struct IndexKeyDescriptor {");
    renderer.line("pub field: &'static str,");
    renderer.line("pub is_multi: bool,");
    renderer.close("}");
    renderer.blank();
    renderer.line("#[derive(Clone, Copy, Debug, PartialEq, Eq)]");
    renderer.open("pub struct IndexDescriptor {");
    renderer.line("pub name: &'static str,");
    renderer.line("pub keys: &'static [IndexKeyDescriptor],");
    renderer.line("pub is_unique: bool,");
    renderer.close("}");
    renderer.blank();
    renderer.line("#[derive(Clone, Copy, Debug, PartialEq, Eq)]");
    renderer.open("pub struct BucketDescriptor {");
    renderer.line("pub name: &'static str,");
    renderer.line("pub key: &'static str,");
    renderer.line("pub max_bytes: ::core::option::Option<u64>,");
    renderer.close("}");
    renderer.blank();
    renderer.line("#[derive(Clone, Copy, Debug, PartialEq, Eq)]");
    renderer.open("pub struct ReferenceDescriptor {");
    renderer.line("pub field: &'static str,");
    renderer.line("pub table: &'static str,");
    renderer.line("pub key: &'static str,");
    renderer.line("pub cascade: bool,");
    renderer.close("}");
    renderer.blank();
    renderer.line("#[derive(Clone, Copy, Debug, PartialEq, Eq)]");
    renderer.open("pub struct JobDescriptor {");
    renderer.line("pub queue: &'static str,");
    renderer.line("pub job: &'static str,");
    renderer.line("pub ordinal: u16,");
    renderer.line("pub priority: u8,");
    renderer.line("pub lease_ms: u64,");
    renderer.line("pub max_retries: u32,");
    renderer.line("pub dedup_field: ::core::option::Option<&'static str>,");
    renderer.close("}");
}

fn table_module(renderer: &mut Renderer<'_>, table: &Table) -> Result<(), BuildError> {
    let module_name = rust_ident(&snake_case(&table.name))
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(table.name_span.start, reason)))?;
    renderer.open(format!("pub mod {module_name} {{"));
    renderer.depth += 1;

    renderer.line(format!(
        "pub const TABLE: super::TableDescriptor = super::TableDescriptor {{ name: {}, primary_key: {} }};",
        rust_string(&table.name),
        rust_string(&table.primary_key)
    ));
    renderer.blank();
    renderer.line("pub const INDEXES: &[super::IndexDescriptor] = &[");
    renderer.indent += 1;
    for index in &table.indexes {
        renderer.open("super::IndexDescriptor {");
        renderer.line(format!("name: {},", rust_string(&index.name)));
        renderer.line("keys: &[");
        renderer.indent += 1;
        for key in &index.keys {
            renderer.line(format!("super::IndexKeyDescriptor {{ field: {}, is_multi: {} }},", rust_string(&key.field), key.is_multi));
        }
        renderer.indent -= 1;
        renderer.line("],");
        renderer.line(format!("is_unique: {},", index.is_unique));
        renderer.close("},");
    }
    renderer.indent -= 1;
    renderer.line("];");
    renderer.blank();
    renderer.line("pub const BUCKETS: &[super::BucketDescriptor] = &[");
    renderer.indent += 1;
    for bucket in &table.buckets {
        renderer.line(format!(
            "super::BucketDescriptor {{ name: {}, key: {}, max_bytes: {} }},",
            rust_string(&bucket.name),
            rust_string(&bucket.key),
            option_literal(bucket.max_bytes)
        ));
    }
    renderer.indent -= 1;
    renderer.line("];");
    renderer.blank();
    renderer.line("pub const REFERENCES: &[super::ReferenceDescriptor] = &[");
    renderer.indent += 1;
    for reference in &table.references {
        renderer.line(format!(
            "super::ReferenceDescriptor {{ field: {}, table: {}, key: {}, cascade: {} }},",
            rust_string(&reference.field),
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

    let primary = primary_key(table, renderer)?;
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

fn key_param(renderer: &Renderer<'_>, ty: &Ty) -> Result<String, BuildError> {
    match ty {
        Ty::Str { .. } => Ok("&str".to_owned()),
        Ty::Optional { inner, .. } => key_param(renderer, inner),
        other => Ok(format!("&{}", renderer.ty(other, &[])?)),
    }
}

fn option_literal<T: std::fmt::Display>(value: Option<T>) -> String {
    match value {
        Some(value) => format!("::core::option::Option::Some({value})"),
        None => "::core::option::Option::None".to_owned(),
    }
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
        "pub const BUCKET: super::super::BucketDescriptor = super::super::BucketDescriptor {{ name: {}, key: {}, max_bytes: {} }};",
        rust_string(&bucket.name),
        rust_string(&bucket.key),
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
        renderer.line(format!(
            "pub const {constant}: super::JobDescriptor = super::JobDescriptor {{ queue: {}, job: {}, ordinal: {}, priority: 1, lease_ms: {}, max_retries: {}, dedup_field: {} }};",
            rust_string(&queue.name),
            rust_string(&job.name),
            job.ordinal,
            lease_ms(job),
            retries(job),
            dedup(job)
        ));
        renderer.blank();
    }

    for job in &jobs {
        data(renderer, &job.name, &job.fields, &["Debug", "Clone", "PartialEq"])?;
        renderer.blank();
    }

    for job in &jobs {
        let job_name =
            rust_ident(&job.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        let function = rust_ident(&snake_case(&job.name))
            .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(job.name_span.start, reason)))?;
        let constant = upper_snake(&job.name);
        renderer.open(format!(
            "pub fn {function}(tx: &mut apsa::db::WriteTx<'_>, job: {job_name}) -> apsa::db::Result<apsa::db::PushOutcome> {{"
        ));
        renderer.line(format!("apsa::db::push(tx, &{constant}, job, ::core::default::Default::default())"));
        renderer.close("}");
        renderer.blank();
        renderer.open(format!(
            "pub fn {function}_with(tx: &mut apsa::db::WriteTx<'_>, job: {job_name}, options: apsa::db::PushOptions) -> apsa::db::Result<apsa::db::PushOutcome> {{"
        ));
        renderer.line(format!("apsa::db::push(tx, &{constant}, job, options)"));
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

    renderer.depth -= 1;
    renderer.close("}");
    Ok(())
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

fn dedup(job: &Job) -> String {
    match job.annotations.iter().find_map(|annotation| match &annotation.kind {
        AnnotationKind::Dedup { field } => Some(rust_string(field)),
        _ => None,
    }) {
        Some(field) => format!("::core::option::Option::Some({field})"),
        None => "::core::option::Option::None".to_owned(),
    }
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

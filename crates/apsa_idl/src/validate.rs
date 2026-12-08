use std::collections::BTreeSet;

use crate::diagnostic::{Diagnostic, Error};
use crate::schema::{Annotation, Backing, DefaultValue, Field, Item, Job, Method, Schema, Table, Ty, Union};

pub fn validate(schema: &Schema) -> Result<(), Error> {
    let mut validator = Validator { schema, diagnostics: Vec::new() };
    validator.run();
    if validator.diagnostics.is_empty() { Ok(()) } else { Err(Error::many(validator.diagnostics)) }
}

struct Validator<'a> {
    schema: &'a Schema,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Copy)]
enum Slot {
    Item,
    Field,
    Variant,
    Method,
    Job,
}

impl Slot {
    fn description(self) -> &'static str {
        match self {
            Self::Item => "an item",
            Self::Field => "a field",
            Self::Variant => "a variant",
            Self::Method => "an rpc method",
            Self::Job => "a job",
        }
    }

    fn allows(self, annotation: &Annotation) -> bool {
        matches!(
            (self, annotation),
            (_, Annotation::Deprecated { .. })
                | (Self::Item, Annotation::RenameAll { .. })
                | (Self::Method, Annotation::Idempotent)
                | (Self::Job, Annotation::Retries { .. })
                | (Self::Job, Annotation::Lease { .. })
                | (Self::Job, Annotation::Dedup { .. })
        )
    }
}

impl Validator<'_> {
    fn run(&mut self) {
        self.check_namespace();
        self.check_imports();

        let mut names = BTreeSet::new();
        for item in &self.schema.items {
            if !names.insert(item.name()) {
                self.error(format!("duplicate item `{}`", item.name()));
            }
        }

        for item in &self.schema.items {
            match item {
                Item::Table(table) => self.check_table(table),
                Item::Enum(enumeration) => self.check_enum(enumeration),
                Item::Union(union) => self.check_union(union),
                Item::Service(service) => self.check_service(service),
                Item::Queue(queue) => self.check_queue(queue),
            }
        }
    }

    fn check_namespace(&mut self) {
        let valid = !self.schema.namespace.is_empty()
            && self.schema.namespace.split('.').all(|segment| {
                let mut characters = segment.chars();
                characters.next().is_some_and(|first| first.is_ascii_lowercase())
                    && characters.all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_')
            });
        if !valid {
            self.error(format!("namespace `{}` must be dot-separated lowercase identifiers", self.schema.namespace));
        }
    }

    fn check_imports(&mut self) {
        let mut paths = BTreeSet::new();
        for import in &self.schema.imports {
            if !paths.insert(&import.path) {
                self.error(format!("duplicate import `{}`", import.path));
            }
        }
    }

    fn check_table(&mut self, table: &Table) {
        let subject = format!("table `{}`", table.name);
        self.check_annotations(&subject, Slot::Item, &table.annotations);
        self.check_reserved(&subject, &table.reserved);
        self.check_fields(&subject, &table.fields, &table.reserved);

        if let Some(primary_key) = &table.primary_key
            && table.fields.iter().all(|field| &field.name != primary_key)
        {
            self.error(format!("{subject}: primary key `{primary_key}` is not a field"));
        }

        let mut index_names = BTreeSet::new();
        for index in &table.indexes {
            if !index_names.insert(&index.name) {
                self.error(format!("{subject}: duplicate index `{}`", index.name));
            }
            for key in &index.keys {
                match table.fields.iter().find(|field| field.name == key.field) {
                    None => self.error(format!("{subject}: index `{}` refers to unknown field `{}`", index.name, key.field)),
                    Some(field) => {
                        if key.is_multi && !matches!(field.ty, Ty::List(_) | Ty::Vec { .. }) {
                            self.error(format!("{subject}: index `{}` marks scalar field `{}` as multi", index.name, key.field));
                        }
                    }
                }
            }
        }

        let mut bucket_names = BTreeSet::new();
        for bucket in &table.buckets {
            if !bucket_names.insert(&bucket.name) {
                self.error(format!("{subject}: duplicate bucket `{}`", bucket.name));
            }
            if table.fields.iter().all(|field| field.name != bucket.key) {
                self.error(format!("{subject}: bucket `{}` uses unknown key field `{}`", bucket.name, bucket.key));
            }
            if bucket.max_bytes == Some(0) {
                self.error(format!("{subject}: bucket `{}` has zero max size", bucket.name));
            }
        }

        let mut reference_fields = BTreeSet::new();
        for reference in &table.references {
            if !reference_fields.insert(&reference.field) {
                self.error(format!("{subject}: duplicate reference for field `{}`", reference.field));
            }
            if table.fields.iter().all(|field| field.name != reference.field) {
                self.error(format!("{subject}: reference uses unknown field `{}`", reference.field));
            }
            if reference.table.contains('.') {
                continue;
            }
            match self.schema.table(&reference.table) {
                None => self.error(format!("{subject}: reference target `{}` is not a table", reference.table)),
                Some(target) => {
                    if target.fields.iter().all(|field| field.name != reference.key) {
                        self.error(format!(
                            "{subject}: reference target `{}({})` has no field `{}`",
                            reference.table, reference.key, reference.key
                        ));
                    }
                }
            }
        }
    }

    fn check_fields(&mut self, subject: &str, fields: &[Field], reserved: &[u16]) {
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for field in fields {
            if field.id == 0 {
                self.error(format!("{subject}: field id 0 is not allowed"));
            }
            if !ids.insert(field.id) {
                self.error(format!("{subject}: duplicate field id {}", field.id));
            }
            if !names.insert(&field.name) {
                self.error(format!("{subject}: duplicate field name `{}`", field.name));
            }
            if reserved.contains(&field.id) {
                self.error(format!("{subject}: field `{}` uses reserved id {}", field.name, field.id));
            }
            let field_subject = format!("{subject} field `{}`", field.name);
            self.check_annotations(&field_subject, Slot::Field, &field.annotations);
            self.check_type(&field_subject, &field.ty);
            self.check_default(&field_subject, &field.ty, field.default.as_ref());
        }
    }

    fn check_reserved(&mut self, subject: &str, reserved: &[u16]) {
        let mut ids = BTreeSet::new();
        for id in reserved {
            if *id == 0 {
                self.error(format!("{subject}: reserved id 0 is not allowed"));
            }
            if !ids.insert(*id) {
                self.error(format!("{subject}: duplicate reserved id {id}"));
            }
        }
    }

    fn check_enum(&mut self, enumeration: &crate::schema::Enum) {
        let subject = format!("enum `{}`", enumeration.name);
        self.check_annotations(&subject, Slot::Item, &enumeration.annotations);
        let mut names = BTreeSet::new();
        let mut values = BTreeSet::new();
        for variant in &enumeration.variants {
            if !names.insert(&variant.name) {
                self.error(format!("{subject}: duplicate variant `{}`", variant.name));
            }
            if !values.insert(variant.value) {
                self.error(format!("{subject}: duplicate variant value {}", variant.value));
            }
            let maximum = match enumeration.backing {
                Backing::U8 => u32::from(u8::MAX),
                Backing::U16 => u32::from(u16::MAX),
                Backing::U32 => u32::MAX,
            };
            if variant.value > maximum {
                self.error(format!("{subject}: variant `{}` value {} does not fit the backing type", variant.name, variant.value));
            }
            self.check_annotations(&format!("{subject} variant `{}`", variant.name), Slot::Variant, &variant.annotations);
        }
    }

    fn check_union(&mut self, union: &Union) {
        let subject = format!("union `{}`", union.name);
        self.check_annotations(&subject, Slot::Item, &union.annotations);
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for variant in &union.variants {
            if variant.id == 0 {
                self.error(format!("{subject}: variant id 0 is not allowed"));
            }
            if !ids.insert(variant.id) {
                self.error(format!("{subject}: duplicate variant id {}", variant.id));
            }
            if !names.insert(&variant.name) {
                self.error(format!("{subject}: duplicate variant `{}`", variant.name));
            }
            let variant_subject = format!("{subject} variant `{}`", variant.name);
            self.check_annotations(&variant_subject, Slot::Variant, &variant.annotations);
            self.check_fields(&variant_subject, &variant.fields, &[]);
        }
    }

    fn check_service(&mut self, service: &crate::schema::Service) {
        let subject = format!("service `{}`", service.name);
        self.check_annotations(&subject, Slot::Item, &service.annotations);
        let mut names = BTreeSet::new();
        let mut ordinals = BTreeSet::new();
        for method in &service.methods {
            self.check_method(&subject, method, &mut names, &mut ordinals);
        }
    }

    fn check_method<'a>(&mut self, subject: &str, method: &'a Method, names: &mut BTreeSet<&'a str>, ordinals: &mut BTreeSet<u16>) {
        if method.ordinal == 0 {
            self.error(format!("{subject}: method ordinal 0 is not allowed"));
        }
        if !names.insert(&method.name) {
            self.error(format!("{subject}: duplicate method `{}`", method.name));
        }
        if !ordinals.insert(method.ordinal) {
            self.error(format!("{subject}: duplicate method ordinal {}", method.ordinal));
        }
        let method_subject = format!("{subject} method `{}`", method.name);
        self.check_annotations(&method_subject, Slot::Method, &method.annotations);
        self.check_type(&method_subject, &method.input);
        self.check_type(&method_subject, &method.output);
        if let Some(throws) = &method.throws {
            self.check_type(&method_subject, throws);
            if let Ty::Named { name, args } = throws
                && args.is_empty()
                && !name.contains('.')
                && self.schema.union(name).is_none()
            {
                self.error(format!("{method_subject}: throws type `{name}` is not a union"));
            }
        }
    }

    fn check_queue(&mut self, queue: &crate::schema::Queue) {
        let subject = format!("queue `{}`", queue.name);
        self.check_annotations(&subject, Slot::Item, &queue.annotations);
        let mut names = BTreeSet::new();
        let mut ordinals = BTreeSet::new();
        for job in &queue.jobs {
            self.check_job(&subject, job, &mut names, &mut ordinals);
        }
    }

    fn check_job<'a>(&mut self, subject: &str, job: &'a Job, names: &mut BTreeSet<&'a str>, ordinals: &mut BTreeSet<u16>) {
        if job.ordinal == 0 {
            self.error(format!("{subject}: job ordinal 0 is not allowed"));
        }
        if !names.insert(&job.name) {
            self.error(format!("{subject}: duplicate job `{}`", job.name));
        }
        if !ordinals.insert(job.ordinal) {
            self.error(format!("{subject}: duplicate job ordinal {}", job.ordinal));
        }
        let job_subject = format!("{subject} job `{}`", job.name);
        self.check_annotations(&job_subject, Slot::Job, &job.annotations);
        self.check_fields(&job_subject, &job.fields, &[]);
        for annotation in &job.annotations {
            match annotation {
                Annotation::Dedup { field } => {
                    if job.fields.iter().all(|candidate| &candidate.name != field) {
                        self.error(format!("{job_subject}: dedup field `{field}` is not a field"));
                    }
                }
                Annotation::Lease { lease_ms } if *lease_ms == 0 => {
                    self.error(format!("{job_subject}: lease must be positive"));
                }
                _ => {}
            }
        }
    }

    fn check_annotations(&mut self, subject: &str, slot: Slot, annotations: &[Annotation]) {
        let mut seen = BTreeSet::new();
        for annotation in annotations {
            if !seen.insert(annotation.name()) {
                self.error(format!("{subject}: duplicate annotation `@{}`", annotation.name()));
            }
            if !slot.allows(annotation) {
                self.error(format!("{subject}: annotation `@{}` is not allowed on {}", annotation.name(), slot.description()));
            }
        }
    }

    fn check_type(&mut self, subject: &str, ty: &Ty) {
        match ty {
            Ty::Named { name, args } => {
                if !name.contains('.') {
                    match self.schema.item(name) {
                        None => self.error(format!("{subject}: unknown type `{name}`")),
                        Some(Item::Service(_)) | Some(Item::Queue(_)) => self.error(format!("{subject}: `{name}` is not a data type")),
                        Some(Item::Table(_) | Item::Enum(_) | Item::Union(_)) => {}
                    }
                }
                for arg in args {
                    self.check_type(subject, arg);
                }
            }
            Ty::Optional(inner) => {
                if inner.is_optional() {
                    self.error(format!("{subject}: nested optional types are not allowed"));
                }
                self.check_type(subject, inner);
            }
            Ty::List(inner) => self.check_type(subject, inner),
            Ty::Vec { item, max } => {
                if *max == Some(0) {
                    self.error(format!("{subject}: vector max must be positive"));
                }
                self.check_type(subject, item);
            }
            Ty::Map { key, value } => {
                self.check_type(subject, key);
                self.check_type(subject, value);
            }
            Ty::Str { max: Some(0) } => {
                self.error(format!("{subject}: string max must be positive"));
            }
            _ => {}
        }
    }

    fn check_default(&mut self, subject: &str, ty: &Ty, default: Option<&DefaultValue>) {
        let Some(default) = default else {
            return;
        };
        if matches!(default, DefaultValue::Default) {
            return;
        }
        let ty = match ty {
            Ty::Optional(inner) => inner.as_ref(),
            other => other,
        };
        let compatible = match (ty, default) {
            (Ty::Bool, DefaultValue::Bool(_)) => true,
            (Ty::Str { .. }, DefaultValue::String(_)) => true,
            (Ty::U8, DefaultValue::Integer(value)) => fits(*value, 0, u8::MAX.into()),
            (Ty::U16, DefaultValue::Integer(value)) => fits(*value, 0, u16::MAX.into()),
            (Ty::U32, DefaultValue::Integer(value)) => fits(*value, 0, u32::MAX.into()),
            (Ty::U64, DefaultValue::Integer(value)) => *value >= 0,
            (Ty::I8, DefaultValue::Integer(value)) => fits(*value, i8::MIN.into(), i8::MAX.into()),
            (Ty::I16, DefaultValue::Integer(value)) => fits(*value, i16::MIN.into(), i16::MAX.into()),
            (Ty::I32, DefaultValue::Integer(value)) => fits(*value, i32::MIN.into(), i32::MAX.into()),
            (Ty::I64, DefaultValue::Integer(_)) => true,
            (Ty::F32 | Ty::F64, DefaultValue::Integer(_) | DefaultValue::Float(_)) => true,
            (Ty::Named { name, args }, DefaultValue::Enum(path)) if args.is_empty() => self.check_enum_default(subject, name, path),
            _ => false,
        };
        if !compatible {
            self.error(format!("{subject}: default value is not compatible with type `{ty}`"));
        }
    }

    fn check_enum_default(&mut self, subject: &str, name: &str, path: &str) -> bool {
        let Some((enumeration, variant)) = path.rsplit_once('.') else {
            return false;
        };
        if enumeration != name {
            return false;
        }
        if name.contains('.') {
            return true;
        }
        match self.schema.item(name) {
            Some(Item::Enum(enumeration)) => {
                if enumeration.variants.iter().any(|it| it.name == variant) {
                    true
                } else {
                    self.error(format!("{subject}: default refers to unknown variant `{path}`"));
                    false
                }
            }
            _ => false,
        }
    }

    fn error(&mut self, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(None, message.into()));
    }
}

fn fits(value: i64, minimum: i128, maximum: i128) -> bool {
    let value = i128::from(value);
    value >= minimum && value <= maximum
}

use std::collections::BTreeSet;

use crate::diagnostic::catalog::Code;
use crate::diagnostic::{Edit, Report, Span};
use crate::schema::{Annotation, AnnotationKind, DefaultValue, Field, Item, Job, Method, ReservedId, Schema, Table, Ty, Union};

pub(crate) fn validate(schema: &Schema) -> Vec<Report> {
    let mut validator = Validator { schema, reports: Vec::new() };
    validator.run();
    validator.reports.sort_by_key(|report| report.span.start);
    validator.reports
}

struct Validator<'a> {
    schema: &'a Schema,
    reports: Vec<Report>,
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

    fn allows(self, kind: &AnnotationKind) -> bool {
        matches!(
            (self, kind),
            (_, AnnotationKind::Deprecated { .. })
                | (Self::Item, AnnotationKind::RenameAll { .. })
                | (Self::Method, AnnotationKind::Idempotent)
                | (Self::Job, AnnotationKind::Retries { .. })
                | (Self::Job, AnnotationKind::Lease { .. })
                | (Self::Job, AnnotationKind::Dedup { .. })
        )
    }
}

impl Validator<'_> {
    fn run(&mut self) {
        self.check_namespace();
        self.check_imports();

        let mut names: BTreeSet<&str> = BTreeSet::new();
        let mut spans = std::collections::BTreeMap::new();
        for item in &self.schema.items {
            if !names.insert(item.name()) {
                let message = format!("{} `{}`", item.kind(), item.name());
                let span = item.name_span();
                let mut report = Report::new(Code::DuplicateItem, span).arg("subject", message);
                if let Some(first) = spans.get(item.name()) {
                    report = report.label(*first, "first declared here");
                }
                self.reports.push(report);
            } else {
                spans.insert(item.name(), item.name_span());
            }
        }

        for item in &self.schema.items {
            match item {
                Item::Struct(structure) => self.check_struct(structure),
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
            self.reports
                .push(Report::new(Code::NamespaceInvalid, self.schema.namespace_span).arg("namespace", self.schema.namespace.clone()));
        }
    }

    fn check_imports(&mut self) {
        let mut paths: BTreeSet<&str> = BTreeSet::new();
        let mut spans = std::collections::BTreeMap::new();
        for import in &self.schema.imports {
            if !paths.insert(&import.path) {
                let mut report = Report::new(Code::DuplicateImport, import.span).arg("path", import.path.clone());
                if let Some(first) = spans.get(import.path.as_str()) {
                    report = report.label(*first, "first imported here");
                }
                self.reports.push(report);
            } else {
                spans.insert(import.path.as_str(), import.span);
            }
        }
    }

    fn check_struct(&mut self, structure: &crate::schema::Struct) {
        let subject = format!("struct `{}`", structure.name);
        self.check_annotations(&subject, Slot::Item, &structure.annotations);
        self.check_reserved(&subject, &structure.reserved);
        self.check_fields(&subject, &structure.fields, &structure.reserved);
    }

    fn check_table(&mut self, table: &Table) {
        let subject = format!("table `{}`", table.name);
        self.check_annotations(&subject, Slot::Item, &table.annotations);
        self.check_reserved(&subject, &table.reserved);
        self.check_fields(&subject, &table.fields, &table.reserved);

        if table.fields.iter().all(|field| field.name != table.primary_key) {
            self.reports.push(
                Report::new(Code::TablePrimaryKeyUnknown, table.primary_key_span)
                    .arg("subject", subject.clone())
                    .arg("key", table.primary_key.clone()),
            );
        }

        let mut index_names: BTreeSet<&str> = BTreeSet::new();
        let mut index_spans = std::collections::BTreeMap::new();
        for index in &table.indexes {
            if !index_names.insert(&index.name) {
                let mut report =
                    Report::new(Code::DuplicateIndex, index.name_span).arg("subject", subject.clone()).arg("name", index.name.clone());
                if let Some(first) = index_spans.get(index.name.as_str()) {
                    report = report.label(*first, "first declared here");
                }
                self.reports.push(report);
            } else {
                index_spans.insert(index.name.as_str(), index.name_span);
            }
            for key in &index.keys {
                match table.fields.iter().find(|field| field.name == key.field) {
                    None => self.reports.push(
                        Report::new(Code::IndexUnknownField, key.span)
                            .arg("subject", subject.clone())
                            .arg("name", index.name.clone())
                            .arg("field", key.field.clone()),
                    ),
                    Some(field) => {
                        if key.is_multi && !matches!(field.ty, Ty::List(_) | Ty::Vec { .. }) {
                            self.reports.push(
                                Report::new(Code::IndexScalarMulti, key.span)
                                    .arg("subject", subject.clone())
                                    .arg("name", index.name.clone())
                                    .arg("field", key.field.clone()),
                            );
                        }
                    }
                }
            }
        }

        let mut bucket_names: BTreeSet<&str> = BTreeSet::new();
        let mut bucket_spans = std::collections::BTreeMap::new();
        for bucket in &table.buckets {
            if !bucket_names.insert(&bucket.name) {
                let mut report =
                    Report::new(Code::DuplicateBucket, bucket.name_span).arg("subject", subject.clone()).arg("name", bucket.name.clone());
                if let Some(first) = bucket_spans.get(bucket.name.as_str()) {
                    report = report.label(*first, "first declared here");
                }
                self.reports.push(report);
            } else {
                bucket_spans.insert(bucket.name.as_str(), bucket.name_span);
            }
            if table.fields.iter().all(|field| field.name != bucket.key) {
                self.reports.push(
                    Report::new(Code::BucketUnknownKey, bucket.key_span)
                        .arg("subject", subject.clone())
                        .arg("name", bucket.name.clone())
                        .arg("field", bucket.key.clone()),
                );
            }
            if bucket.max_bytes == Some(0) {
                self.reports.push(
                    Report::new(Code::BucketEmpty, bucket.max_span.unwrap_or(bucket.span))
                        .arg("subject", subject.clone())
                        .arg("name", bucket.name.clone()),
                );
            }
        }

        let mut reference_fields: BTreeSet<&str> = BTreeSet::new();
        let mut reference_spans = std::collections::BTreeMap::new();
        for reference in &table.references {
            if !reference_fields.insert(&reference.field) {
                let mut report = Report::new(Code::DuplicateReference, reference.field_span)
                    .arg("subject", subject.clone())
                    .arg("field", reference.field.clone());
                if let Some(first) = reference_spans.get(reference.field.as_str()) {
                    report = report.label(*first, "first reference here");
                }
                self.reports.push(report);
            } else {
                reference_spans.insert(reference.field.as_str(), reference.field_span);
            }
            if table.fields.iter().all(|field| field.name != reference.field) {
                self.reports.push(
                    Report::new(Code::ReferenceFieldUnknown, reference.field_span)
                        .arg("subject", subject.clone())
                        .arg("field", reference.field.clone()),
                );
            }
            if reference.table.contains('.') {
                continue;
            }
            match self.schema.table(&reference.table) {
                None => self.reports.push(
                    Report::new(Code::ReferenceTargetNotTable, reference.table_span)
                        .arg("subject", subject.clone())
                        .arg("table", reference.table.clone()),
                ),
                Some(target) => {
                    if target.fields.iter().all(|field| field.name != reference.key) {
                        self.reports.push(
                            Report::new(Code::ReferenceKeyUnknown, reference.key_span)
                                .arg("subject", subject.clone())
                                .arg("table", reference.table.clone())
                                .arg("key", reference.key.clone()),
                        );
                    }
                }
            }
        }
    }

    fn check_fields(&mut self, subject: &str, fields: &[Field], reserved: &[ReservedId]) {
        let mut ids = std::collections::BTreeMap::new();
        let mut names = std::collections::BTreeMap::new();
        for field in fields {
            if field.id == 0 {
                self.reports.push(Report::new(Code::FieldIdZero, field.id_span).arg("subject", subject.to_owned()));
            }
            if let Some(first) = ids.get(&field.id) {
                let mut report =
                    Report::new(Code::DuplicateFieldId, field.id_span).arg("subject", subject.to_owned()).arg("id", field.id.to_string());
                report = report.label(*first, "first used here");
                self.reports.push(report);
            } else {
                ids.insert(field.id, field.id_span);
            }
            if let Some(first) = names.get(field.name.as_str()) {
                let mut report = Report::new(Code::DuplicateFieldName, field.name_span)
                    .arg("subject", subject.to_owned())
                    .arg("name", field.name.clone());
                report = report.label(*first, "first declared here");
                self.reports.push(report);
            } else {
                names.insert(field.name.as_str(), field.name_span);
            }
            if reserved.iter().any(|id| id.value == field.id) {
                self.reports.push(
                    Report::new(Code::FieldIdReserved, field.id_span)
                        .arg("subject", subject.to_owned())
                        .arg("name", field.name.clone())
                        .arg("id", field.id.to_string()),
                );
            }
            let field_subject = format!("{subject} field `{}`", field.name);
            self.check_annotations(&field_subject, Slot::Field, &field.annotations);
            self.check_type(&field_subject, &field.ty, field.ty_span);
            self.check_default(&field_subject, field);
        }
    }

    fn check_reserved(&mut self, subject: &str, reserved: &[ReservedId]) {
        let mut ids = std::collections::BTreeMap::new();
        for id in reserved {
            if id.value == 0 {
                self.reports.push(Report::new(Code::ReservedIdZero, id.span).arg("subject", subject.to_owned()));
            }
            if let Some(first) = ids.get(&id.value) {
                let mut report =
                    Report::new(Code::DuplicateReservedId, id.span).arg("subject", subject.to_owned()).arg("id", id.value.to_string());
                report = report.label(*first, "first listed here");
                self.reports.push(report);
            } else {
                ids.insert(id.value, id.span);
            }
        }
    }

    fn check_enum(&mut self, enumeration: &crate::schema::Enum) {
        let subject = format!("enum `{}`", enumeration.name);
        self.check_annotations(&subject, Slot::Item, &enumeration.annotations);
        let mut names = std::collections::BTreeMap::new();
        let mut values = std::collections::BTreeMap::new();
        for variant in &enumeration.variants {
            if let Some(first) = names.get(variant.name.as_str()) {
                let mut report = Report::new(Code::DuplicateEnumVariant, variant.name_span)
                    .arg("subject", subject.clone())
                    .arg("name", variant.name.clone());
                report = report.label(*first, "first declared here");
                self.reports.push(report);
            } else {
                names.insert(variant.name.as_str(), variant.name_span);
            }
            if let Some(first) = values.get(&variant.value) {
                let mut report = Report::new(Code::DuplicateEnumValue, variant.value_span)
                    .arg("subject", subject.clone())
                    .arg("value", variant.value.to_string());
                report = report.label(*first, "first used here");
                self.reports.push(report);
            } else {
                values.insert(variant.value, variant.value_span);
            }
            if variant.value > enumeration.backing.maximum() {
                self.reports.push(
                    Report::new(Code::EnumValueBacking, variant.value_span)
                        .arg("subject", subject.clone())
                        .arg("name", variant.name.clone())
                        .arg("value", variant.value.to_string())
                        .arg("backing", enumeration.backing.as_str().to_owned()),
                );
            }
            self.check_annotations(&format!("{subject} variant `{}`", variant.name), Slot::Variant, &variant.annotations);
        }
    }

    fn check_union(&mut self, union: &Union) {
        let subject = format!("union `{}`", union.name);
        self.check_annotations(&subject, Slot::Item, &union.annotations);
        let mut ids = std::collections::BTreeMap::new();
        let mut names = std::collections::BTreeMap::new();
        for variant in &union.variants {
            if variant.id == 0 {
                self.reports.push(Report::new(Code::UnionVariantIdZero, variant.id_span).arg("subject", subject.clone()));
            }
            if let Some(first) = ids.get(&variant.id) {
                let mut report = Report::new(Code::DuplicateUnionVariantId, variant.id_span)
                    .arg("subject", subject.clone())
                    .arg("id", variant.id.to_string());
                report = report.label(*first, "first used here");
                self.reports.push(report);
            } else {
                ids.insert(variant.id, variant.id_span);
            }
            if let Some(first) = names.get(variant.name.as_str()) {
                let mut report = Report::new(Code::DuplicateUnionVariant, variant.name_span)
                    .arg("subject", subject.clone())
                    .arg("name", variant.name.clone());
                report = report.label(*first, "first declared here");
                self.reports.push(report);
            } else {
                names.insert(variant.name.as_str(), variant.name_span);
            }
            let variant_subject = format!("{subject} variant `{}`", variant.name);
            self.check_annotations(&variant_subject, Slot::Variant, &variant.annotations);
            self.check_fields(&variant_subject, &variant.fields, &[]);
        }
    }

    fn check_service(&mut self, service: &crate::schema::Service) {
        let subject = format!("service `{}`", service.name);
        self.check_annotations(&subject, Slot::Item, &service.annotations);
        let mut names = std::collections::BTreeMap::new();
        let mut ordinals = std::collections::BTreeMap::new();
        for method in &service.methods {
            self.check_method(&subject, method, &mut names, &mut ordinals);
        }
    }

    fn check_method<'a>(
        &mut self,
        subject: &str,
        method: &'a Method,
        names: &mut std::collections::BTreeMap<&'a str, Span>,
        ordinals: &mut std::collections::BTreeMap<u16, Span>,
    ) {
        if method.ordinal == 0 {
            self.reports.push(Report::new(Code::MethodOrdinalZero, method.ordinal_span).arg("subject", subject.to_owned()));
        }
        if let Some(first) = names.get(method.name.as_str()) {
            let mut report =
                Report::new(Code::DuplicateMethod, method.name_span).arg("subject", subject.to_owned()).arg("name", method.name.clone());
            report = report.label(*first, "first declared here");
            self.reports.push(report);
        } else {
            names.insert(method.name.as_str(), method.name_span);
        }
        if let Some(first) = ordinals.get(&method.ordinal) {
            let mut report = Report::new(Code::DuplicateMethodOrdinal, method.ordinal_span)
                .arg("subject", subject.to_owned())
                .arg("ordinal", method.ordinal.to_string());
            report = report.label(*first, "first used here");
            self.reports.push(report);
        } else {
            ordinals.insert(method.ordinal, method.ordinal_span);
        }
        let method_subject = format!("{subject} method `{}`", method.name);
        self.check_annotations(&method_subject, Slot::Method, &method.annotations);
        self.check_type(&method_subject, &method.input, method.span);
        self.check_type(&method_subject, &method.output, method.span);
        if let Some(throws) = &method.throws {
            self.check_type(&method_subject, throws, method.span);
            if let Ty::Named { name, args, .. } = throws
                && args.is_empty()
                && !name.contains('.')
                && self.schema.union(name).is_none()
            {
                self.reports.push(
                    Report::new(Code::ThrowsNotUnion, throws.span().unwrap_or(method.span))
                        .arg("subject", method_subject.clone())
                        .arg("name", name.clone()),
                );
            }
        }
    }

    fn check_queue(&mut self, queue: &crate::schema::Queue) {
        let subject = format!("queue `{}`", queue.name);
        self.check_annotations(&subject, Slot::Item, &queue.annotations);
        let mut names = std::collections::BTreeMap::new();
        let mut ordinals = std::collections::BTreeMap::new();
        for job in &queue.jobs {
            self.check_job(&subject, job, &mut names, &mut ordinals);
        }
    }

    fn check_job<'a>(
        &mut self,
        subject: &str,
        job: &'a Job,
        names: &mut std::collections::BTreeMap<&'a str, Span>,
        ordinals: &mut std::collections::BTreeMap<u16, Span>,
    ) {
        if job.ordinal == 0 {
            self.reports.push(Report::new(Code::JobOrdinalZero, job.ordinal_span).arg("subject", subject.to_owned()));
        }
        if let Some(first) = names.get(job.name.as_str()) {
            let mut report =
                Report::new(Code::DuplicateJob, job.name_span).arg("subject", subject.to_owned()).arg("name", job.name.clone());
            report = report.label(*first, "first declared here");
            self.reports.push(report);
        } else {
            names.insert(job.name.as_str(), job.name_span);
        }
        if let Some(first) = ordinals.get(&job.ordinal) {
            let mut report = Report::new(Code::DuplicateJobOrdinal, job.ordinal_span)
                .arg("subject", subject.to_owned())
                .arg("ordinal", job.ordinal.to_string());
            report = report.label(*first, "first used here");
            self.reports.push(report);
        } else {
            ordinals.insert(job.ordinal, job.ordinal_span);
        }
        let job_subject = format!("{subject} job `{}`", job.name);
        self.check_annotations(&job_subject, Slot::Job, &job.annotations);
        self.check_fields(&job_subject, &job.fields, &[]);
        for annotation in &job.annotations {
            match &annotation.kind {
                AnnotationKind::Dedup { field } => {
                    if job.fields.iter().all(|candidate| &candidate.name != field) {
                        self.reports.push(
                            Report::new(Code::DedupUnknownField, annotation.span)
                                .arg("subject", job_subject.clone())
                                .arg("field", field.clone())
                                .fix(vec![Edit {
                                    start: annotation.span.start as u32,
                                    end: annotation.span.end as u32,
                                    text: String::new(),
                                }]),
                        );
                    }
                }
                AnnotationKind::Lease { lease_ms } if *lease_ms == 0 => {
                    self.reports.push(Report::new(Code::LeaseZero, annotation.span).arg("subject", job_subject.clone()));
                }
                _ => {}
            }
        }
    }

    fn check_annotations(&mut self, subject: &str, slot: Slot, annotations: &[Annotation]) {
        let mut seen: std::collections::BTreeMap<&str, Span> = std::collections::BTreeMap::new();
        for annotation in annotations {
            let name = annotation.kind.name();
            if let Some(first) = seen.get(name) {
                let mut report =
                    Report::new(Code::DuplicateAnnotation, annotation.span).arg("subject", subject.to_owned()).arg("name", name.to_owned());
                report = report.label(*first, "first used here");
                self.reports.push(report.fix(vec![Edit {
                    start: annotation.span.start as u32,
                    end: annotation.span.end as u32,
                    text: String::new(),
                }]));
            } else {
                seen.insert(name, annotation.span);
            }
            if !slot.allows(&annotation.kind) {
                self.reports.push(
                    Report::new(Code::AnnotationNotAllowed, annotation.span)
                        .arg("subject", subject.to_owned())
                        .arg("name", name.to_owned())
                        .arg("slot", slot.description().to_owned())
                        .fix(vec![Edit { start: annotation.span.start as u32, end: annotation.span.end as u32, text: String::new() }]),
                );
            }
        }
    }

    fn check_type(&mut self, subject: &str, ty: &Ty, fallback: Span) {
        let span = ty.span().unwrap_or(fallback);
        match ty {
            Ty::Named { name, args, .. } => {
                if !name.contains('.') {
                    match self.schema.item(name) {
                        None => self
                            .reports
                            .push(Report::new(Code::UnknownType, span).arg("subject", subject.to_owned()).arg("name", name.clone())),
                        Some(Item::Service(_) | Item::Queue(_)) => {
                            let kind = self.schema.item(name).map(Item::kind).unwrap_or_default();
                            self.reports.push(
                                Report::new(Code::NotADataType, span)
                                    .arg("subject", subject.to_owned())
                                    .arg("name", name.clone())
                                    .arg("kind", kind.to_owned()),
                            );
                        }
                        Some(Item::Struct(_) | Item::Table(_) | Item::Enum(_) | Item::Union(_)) => {}
                    }
                }
                for arg in args {
                    self.check_type(subject, arg, span);
                }
            }
            Ty::Optional { inner, span } => {
                if inner.is_optional() {
                    self.reports.push(
                        Report::new(Code::NestedOptional, *span)
                            .arg("subject", subject.to_owned())
                            .arg("ty", ty.to_string())
                            .fix(vec![Edit { start: (span.end.saturating_sub(1)) as u32, end: span.end as u32, text: String::new() }]),
                    );
                }
                self.check_type(subject, inner, *span);
            }
            Ty::List(inner) => self.check_type(subject, inner, span),
            Ty::Vec { item, max, span } => {
                if *max == Some(0) {
                    self.reports.push(Report::new(Code::VecMaxZero, *span).arg("subject", subject.to_owned()));
                }
                self.check_type(subject, item, *span);
            }
            Ty::Map { key, value } => {
                self.check_type(subject, key, span);
                self.check_type(subject, value, span);
            }
            Ty::Str { max: Some(0), span } => {
                self.reports.push(Report::new(Code::StrMaxZero, *span).arg("subject", subject.to_owned()));
            }
            _ => {}
        }
    }

    fn check_default(&mut self, subject: &str, field: &Field) {
        let Some(default) = field.default.as_ref() else {
            return;
        };
        if matches!(default, DefaultValue::Default) {
            return;
        }
        let span = field.default_span.unwrap_or(field.span);
        let ty = match &field.ty {
            Ty::Optional { inner, .. } => inner.as_ref(),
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
            (Ty::Named { name, args, .. }, DefaultValue::Enum(path)) if args.is_empty() => {
                self.check_enum_default(subject, span, name, path)
            }
            _ => false,
        };
        if !compatible {
            let mut report =
                Report::new(Code::DefaultTypeMismatch, span).arg("subject", subject.to_owned()).arg("ty", field.ty.to_string());
            if let Some(default_span) = field.default_span {
                report = report.fix(vec![Edit { start: default_span.start as u32, end: default_span.end as u32, text: String::new() }]);
            }
            self.reports.push(report);
        }
    }

    fn check_enum_default(&mut self, subject: &str, span: Span, name: &str, path: &str) -> bool {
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
                if enumeration.variants.iter().any(|candidate| candidate.name == variant) {
                    true
                } else {
                    self.reports.push(
                        Report::new(Code::UnknownEnumVariant, span)
                            .arg("subject", subject.to_owned())
                            .arg("path", path.to_owned())
                            .arg("name", name.to_owned()),
                    );
                    false
                }
            }
            _ => false,
        }
    }
}

fn fits(value: i64, minimum: i128, maximum: i128) -> bool {
    let value = i128::from(value);
    value >= minimum && value <= maximum
}

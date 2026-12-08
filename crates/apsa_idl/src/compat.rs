use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::schema::{
    Annotation, AnnotationKind, Enum, Field, Index, Item, Job, Method, Queue, Schema, Service, Table, Union, reserved_ids,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeSeverity {
    Safe,
    Breaking,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub severity: ChangeSeverity,
    pub subject: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeReport {
    pub changes: Vec<Change>,
}

pub fn check(old: &Schema, new: &Schema) -> ChangeReport {
    let mut checker = Checker { old, new, report: ChangeReport::default() };
    checker.run();
    checker.report
}

impl ChangeReport {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn is_breaking(&self) -> bool {
        self.changes.iter().any(|change| change.severity == ChangeSeverity::Breaking)
    }
}

impl fmt::Display for ChangeReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, change) in self.changes.iter().enumerate() {
            if index > 0 {
                formatter.write_str("\n")?;
            }
            write!(formatter, "{change}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Change {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            ChangeSeverity::Safe => "safe",
            ChangeSeverity::Breaking => "breaking",
        };
        write!(formatter, "{severity}: {}: {}", self.subject, self.detail)
    }
}

struct Checker<'a> {
    old: &'a Schema,
    new: &'a Schema,
    report: ChangeReport,
}

impl Checker<'_> {
    fn run(&mut self) {
        if self.old.namespace != self.new.namespace {
            self.breaking("schema".to_owned(), format!("namespace changed from `{}` to `{}`", self.old.namespace, self.new.namespace));
        }
        for item in &self.old.items {
            match self.new.item(item.name()) {
                None => self.breaking(format!("{} `{}`", item.kind(), item.name()), "removed".to_owned()),
                Some(next) if next.kind() != item.kind() => {
                    self.breaking(format!("item `{}`", item.name()), format!("changed kind from {} to {}", item.kind(), next.kind()))
                }
                Some(next) => self.compare_item(item, next),
            }
        }
        for item in &self.new.items {
            if self.old.item(item.name()).is_none() {
                self.safe(format!("{} `{}`", item.kind(), item.name()), "added".to_owned());
            }
        }
    }

    fn compare_item(&mut self, old: &Item, new: &Item) {
        match (old, new) {
            (Item::Struct(old), Item::Struct(new)) => self.compare_struct(old, new),
            (Item::Table(old), Item::Table(new)) => self.compare_table(old, new),
            (Item::Enum(old), Item::Enum(new)) => self.compare_enum(old, new),
            (Item::Union(old), Item::Union(new)) => self.compare_union(old, new),
            (Item::Service(old), Item::Service(new)) => self.compare_service(old, new),
            (Item::Queue(old), Item::Queue(new)) => self.compare_queue(old, new),
            _ => {}
        }
    }

    fn compare_struct(&mut self, old: &crate::schema::Struct, new: &crate::schema::Struct) {
        let subject = format!("struct `{}`", old.name);
        self.compare_fields(&subject, &old.fields, &new.fields, &reserved_ids(&old.reserved));
        self.compare_reserved(&subject, &reserved_ids(&old.reserved), &reserved_ids(&new.reserved));
    }

    fn compare_table(&mut self, old: &Table, new: &Table) {
        let subject = format!("table `{}`", old.name);
        if old.primary_key != new.primary_key {
            self.breaking(subject.clone(), format!("primary key changed from `{}` to `{}`", old.primary_key, new.primary_key));
        }
        self.compare_fields(&subject, &old.fields, &new.fields, &reserved_ids(&old.reserved));
        self.compare_reserved(&subject, &reserved_ids(&old.reserved), &reserved_ids(&new.reserved));

        let new_indexes: BTreeMap<&str, &Index> = new.indexes.iter().map(|index| (index.name.as_str(), index)).collect();
        for index in &old.indexes {
            match new_indexes.get(index.name.as_str()) {
                None => self.breaking(subject.clone(), format!("index `{}` removed", index.name)),
                Some(next) => {
                    if index.keys != next.keys {
                        self.breaking(subject.clone(), format!("index `{}` keys changed", index.name));
                    }
                    if index.is_unique != next.is_unique {
                        self.breaking(subject.clone(), format!("index `{}` uniqueness changed", index.name));
                    }
                }
            }
        }
        for index in &new.indexes {
            if old.indexes.iter().all(|it| it.name != index.name) {
                self.safe(subject.clone(), format!("index `{}` added", index.name));
            }
        }

        let new_buckets: BTreeMap<&str, &crate::schema::Bucket> = new.buckets.iter().map(|bucket| (bucket.name.as_str(), bucket)).collect();
        for bucket in &old.buckets {
            match new_buckets.get(bucket.name.as_str()) {
                None => self.breaking(subject.clone(), format!("bucket `{}` removed", bucket.name)),
                Some(next) => {
                    if bucket.key != next.key {
                        self.breaking(subject.clone(), format!("bucket `{}` key field changed", bucket.name));
                    }
                    if bucket.max_bytes != next.max_bytes {
                        self.breaking(subject.clone(), format!("bucket `{}` max size changed", bucket.name));
                    }
                }
            }
        }
        for bucket in &new.buckets {
            if old.buckets.iter().all(|it| it.name != bucket.name) {
                self.safe(subject.clone(), format!("bucket `{}` added", bucket.name));
            }
        }

        let new_references: BTreeMap<&str, &crate::schema::Reference> =
            new.references.iter().map(|reference| (reference.field.as_str(), reference)).collect();
        for reference in &old.references {
            match new_references.get(reference.field.as_str()) {
                None => self.breaking(subject.clone(), format!("reference on `{}` removed", reference.field)),
                Some(next) => {
                    if reference.table != next.table || reference.key != next.key {
                        self.breaking(subject.clone(), format!("reference on `{}` target changed", reference.field));
                    }
                    if reference.is_cascade != next.is_cascade {
                        self.breaking(subject.clone(), format!("reference on `{}` cascade changed", reference.field));
                    }
                }
            }
        }
        for reference in &new.references {
            if old.references.iter().all(|it| it.field != reference.field) {
                self.safe(subject.clone(), format!("reference on `{}` added", reference.field));
            }
        }
    }

    fn compare_fields(&mut self, subject: &str, old: &[Field], new: &[Field], old_reserved: &[u16]) {
        let new_by_id: BTreeMap<u16, &Field> = new.iter().map(|field| (field.id, field)).collect();
        let old_ids: BTreeSet<u16> = old.iter().map(|field| field.id).collect();

        for field in old {
            match new_by_id.get(&field.id) {
                None => self.breaking(subject.to_owned(), format!("field {} (`{}`) removed", field.id, field.name)),
                Some(next) => {
                    if field.name != next.name {
                        self.safe(subject.to_owned(), format!("field {} renamed from `{}` to `{}`", field.id, field.name, next.name));
                    }
                    if field.ty != next.ty {
                        self.breaking(
                            subject.to_owned(),
                            format!("field {} (`{}`) type changed from `{}` to `{}`", field.id, field.name, field.ty, next.ty),
                        );
                    }
                    if field.default != next.default {
                        self.breaking(subject.to_owned(), format!("field {} (`{}`) default changed", field.id, field.name));
                    }
                }
            }
        }

        for field in new {
            if old_ids.contains(&field.id) {
                continue;
            }
            if old_reserved.contains(&field.id) {
                self.breaking(subject.to_owned(), format!("field {} (`{}`) reuses reserved id", field.id, field.name));
            } else if field.default.is_some() || field.ty.is_optional() {
                self.safe(subject.to_owned(), format!("field {} (`{}`) added", field.id, field.name));
            } else {
                self.breaking(
                    subject.to_owned(),
                    format!("field {} (`{}`) added without a default or optional type", field.id, field.name),
                );
            }
        }
    }

    fn compare_reserved(&mut self, subject: &str, old: &[u16], new: &[u16]) {
        let added: Vec<u16> = new.iter().copied().filter(|id| !old.contains(id)).collect();
        if !added.is_empty() {
            self.safe(subject.to_owned(), format!("ids {added:?} reserved"));
        }
    }

    fn compare_enum(&mut self, old: &Enum, new: &Enum) {
        let subject = format!("enum `{}`", old.name);
        if old.backing != new.backing {
            self.breaking(subject.clone(), "backing type changed".to_owned());
        }
        let new_by_value: BTreeMap<u32, &crate::schema::EnumVariant> =
            new.variants.iter().map(|variant| (variant.value, variant)).collect();
        for variant in &old.variants {
            match new_by_value.get(&variant.value) {
                None => self.breaking(subject.clone(), format!("variant `{}` ({}) removed", variant.name, variant.value)),
                Some(next) => {
                    if variant.name != next.name {
                        self.safe(subject.clone(), format!("variant {} renamed from `{}` to `{}`", variant.value, variant.name, next.name));
                    }
                }
            }
        }
        for variant in &new.variants {
            if old.variants.iter().all(|it| it.value != variant.value) {
                self.safe(subject.clone(), format!("variant `{}` ({}) added", variant.name, variant.value));
            }
        }
    }

    fn compare_union(&mut self, old: &Union, new: &Union) {
        let subject = format!("union `{}`", old.name);
        let new_by_id: BTreeMap<u16, &crate::schema::UnionVariant> = new.variants.iter().map(|variant| (variant.id, variant)).collect();
        let old_ids: BTreeSet<u16> = old.variants.iter().map(|variant| variant.id).collect();

        for variant in &old.variants {
            match new_by_id.get(&variant.id) {
                None => self.breaking(subject.clone(), format!("variant {} (`{}`) removed", variant.id, variant.name)),
                Some(next) => {
                    if variant.name != next.name {
                        self.safe(subject.clone(), format!("variant {} renamed from `{}` to `{}`", variant.id, variant.name, next.name));
                    }
                    let variant_subject = format!("{subject} variant {} (`{}`)", variant.id, variant.name);
                    self.compare_fields(&variant_subject, &variant.fields, &next.fields, &[]);
                }
            }
        }
        for variant in &new.variants {
            if !old_ids.contains(&variant.id) {
                self.safe(subject.clone(), format!("variant {} (`{}`) added", variant.id, variant.name));
            }
        }
    }

    fn compare_service(&mut self, old: &Service, new: &Service) {
        let subject = format!("service `{}`", old.name);
        let new_by_ordinal: BTreeMap<u16, &Method> = new.methods.iter().map(|method| (method.ordinal, method)).collect();
        let new_by_name: BTreeMap<&str, &Method> = new.methods.iter().map(|method| (method.name.as_str(), method)).collect();
        let old_by_name: BTreeMap<&str, &Method> = old.methods.iter().map(|method| (method.name.as_str(), method)).collect();

        for method in &old.methods {
            match new_by_ordinal.get(&method.ordinal) {
                None => match new_by_name.get(method.name.as_str()) {
                    Some(next) if next.ordinal != method.ordinal => self.breaking(
                        subject.clone(),
                        format!("method `{}` ordinal changed from {} to {}", method.name, method.ordinal, next.ordinal),
                    ),
                    _ => self.breaking(subject.clone(), format!("method `{}` ({}) removed", method.name, method.ordinal)),
                },
                Some(next) => {
                    let method_subject = format!("{subject} method `{}`", method.name);
                    if method.name != next.name {
                        self.safe(subject.clone(), format!("method {} renamed from `{}` to `{}`", method.ordinal, method.name, next.name));
                    }
                    if method.input != next.input {
                        self.breaking(method_subject.clone(), format!("input type changed from `{}` to `{}`", method.input, next.input));
                    }
                    if method.output != next.output {
                        self.breaking(method_subject.clone(), format!("output type changed from `{}` to `{}`", method.output, next.output));
                    }
                    match (&method.throws, &next.throws) {
                        (None, None) => {}
                        (None, Some(throws)) => self.breaking(method_subject.clone(), format!("throws `{throws}` added")),
                        (Some(throws), None) => self.safe(method_subject.clone(), format!("throws `{throws}` removed")),
                        (Some(before), Some(after)) if before != after => {
                            self.breaking(method_subject.clone(), format!("throws changed from `{before}` to `{after}`"))
                        }
                        (Some(_), Some(_)) => {}
                    }
                    let was_idempotent = is_idempotent(&method.annotations);
                    let is_idempotent = is_idempotent(&next.annotations);
                    match (was_idempotent, is_idempotent) {
                        (false, true) => self.safe(method_subject, "annotation `@idempotent` added".to_owned()),
                        (true, false) => self.breaking(method_subject, "annotation `@idempotent` removed".to_owned()),
                        _ => {}
                    }
                }
            }
        }

        for method in &new.methods {
            if old_by_name.contains_key(method.name.as_str()) || old.methods.iter().any(|it| it.ordinal == method.ordinal) {
                continue;
            }
            self.safe(subject.clone(), format!("method `{}` ({}) added", method.name, method.ordinal));
        }
    }

    fn compare_queue(&mut self, old: &Queue, new: &Queue) {
        let subject = format!("queue `{}`", old.name);
        let new_by_ordinal: BTreeMap<u16, &Job> = new.jobs.iter().map(|job| (job.ordinal, job)).collect();
        let new_by_name: BTreeMap<&str, &Job> = new.jobs.iter().map(|job| (job.name.as_str(), job)).collect();

        for job in &old.jobs {
            match new_by_ordinal.get(&job.ordinal) {
                None => match new_by_name.get(job.name.as_str()) {
                    Some(next) if next.ordinal != job.ordinal => self
                        .breaking(subject.clone(), format!("job `{}` ordinal changed from {} to {}", job.name, job.ordinal, next.ordinal)),
                    _ => self.breaking(subject.clone(), format!("job `{}` ({}) removed", job.name, job.ordinal)),
                },
                Some(next) => {
                    if job.name != next.name {
                        self.safe(subject.clone(), format!("job {} renamed from `{}` to `{}`", job.ordinal, job.name, next.name));
                    }
                    let job_subject = format!("{subject} job `{}`", job.name);
                    self.compare_fields(&job_subject, &job.fields, &next.fields, &[]);
                }
            }
        }

        let old_by_name: BTreeMap<&str, &Job> = old.jobs.iter().map(|job| (job.name.as_str(), job)).collect();
        for job in &new.jobs {
            if old_by_name.contains_key(job.name.as_str()) || old.jobs.iter().any(|it| it.ordinal == job.ordinal) {
                continue;
            }
            self.safe(subject.clone(), format!("job `{}` ({}) added", job.name, job.ordinal));
        }
    }

    fn safe(&mut self, subject: String, detail: String) {
        self.report.changes.push(Change { severity: ChangeSeverity::Safe, subject, detail });
    }

    fn breaking(&mut self, subject: String, detail: String) {
        self.report.changes.push(Change { severity: ChangeSeverity::Breaking, subject, detail });
    }
}

fn is_idempotent(annotations: &[Annotation]) -> bool {
    annotations.iter().any(|annotation| matches!(annotation.kind, AnnotationKind::Idempotent))
}

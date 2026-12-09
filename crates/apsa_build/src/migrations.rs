use std::collections::{BTreeMap, BTreeSet};

use apsa_idl::{Item, Job, Table};
use serde::Serialize;

use crate::error::BuildError;
use crate::naming::{rust_ident, rust_string};
use crate::snapshot::Snapshot;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    CreateTable { table: String },
    DropTable { table: String },
    AddField { table: String, field: String, id: u16 },
    DropField { table: String, field: String, id: u16 },
    ChangeField { table: String, field: String, detail: String },
    AddIndex { table: String, index: String },
    DropIndex { table: String, index: String },
    AddBucket { table: String, bucket: String },
    DropBucket { table: String, bucket: String },
    AddReference { table: String, field: String, target: String },
    DropReference { table: String, field: String },
    AddQueue { queue: String },
    DropQueue { queue: String },
    AddJob { queue: String, job: String },
    DropJob { queue: String, job: String },
    TransformRows { table: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MigrationPlan {
    pub version: u64,
    pub steps: Vec<Step>,
}

impl MigrationPlan {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn render(&self, name: &str) -> Result<MigrationSkeleton, BuildError> {
        let type_name =
            rust_ident(&pascal_case(name)).map_err(|reason| BuildError::InvalidIdentifier(crate::error::SourceError::new(name, reason)))?;
        let literal = rust_string(name);
        let mut out = String::new();
        out.push_str(&format!("pub struct {type_name};\n\n"));
        out.push_str(&format!("impl apsa::db::Migration for {type_name} {{\n"));
        out.push_str(&format!("    fn version(&self) -> u64 {{\n        {}\n    }}\n\n", self.version));
        out.push_str(&format!("    fn name(&self) -> &'static str {{\n        {literal}\n    }}\n\n"));
        out.push_str("    fn up(&self, tx: &mut apsa::db::MigrationTx<'_>) -> apsa::db::Result<()> {\n");
        for step in &self.steps {
            out.push_str(&render_step(step));
        }
        out.push_str("        ::core::result::Result::Ok(())\n");
        out.push_str("    }\n");
        out.push_str("}\n");
        Ok(MigrationSkeleton { version: self.version, name: name.to_owned(), contents: out })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationSkeleton {
    pub version: u64,
    pub name: String,
    pub contents: String,
}

#[must_use]
pub fn plan(previous: &Snapshot, current: &Snapshot, version: u64) -> MigrationPlan {
    let old_tables = tables(&previous.modules);
    let new_tables = tables(&current.modules);
    let mut steps = Vec::new();

    for (name, old) in &old_tables {
        match new_tables.get(name) {
            None => steps.push(Step::DropTable { table: (*name).to_owned() }),
            Some(new) => diff_table(name, old, new, &mut steps),
        }
    }
    for name in new_tables.keys() {
        if !old_tables.contains_key(name) {
            steps.push(Step::CreateTable { table: (*name).to_owned() });
        }
    }

    let old_queues = queues(&previous.modules);
    let new_queues = queues(&current.modules);
    for (name, old) in &old_queues {
        match new_queues.get(name) {
            None => steps.push(Step::DropQueue { queue: (*name).to_owned() }),
            Some(new) => diff_queue(name, old, new, &mut steps),
        }
    }
    for name in new_queues.keys() {
        if !old_queues.contains_key(name) {
            steps.push(Step::AddQueue { queue: (*name).to_owned() });
        }
    }

    MigrationPlan { version, steps }
}

fn diff_table(name: &str, old: &Table, new: &Table, steps: &mut Vec<Step>) {
    let old_fields: BTreeMap<u16, _> = old.fields.iter().map(|field| (field.id, field)).collect();
    let new_fields: BTreeMap<u16, _> = new.fields.iter().map(|field| (field.id, field)).collect();
    let mut needs_transform = false;

    for (id, field) in &old_fields {
        match new_fields.get(id) {
            None => {
                steps.push(Step::DropField { table: name.to_owned(), field: field.name.clone(), id: *id });
                needs_transform = true;
            }
            Some(next) => {
                if field.ty != next.ty {
                    steps.push(Step::ChangeField {
                        table: name.to_owned(),
                        field: next.name.clone(),
                        detail: format!("{} -> {}", field.ty, next.ty),
                    });
                    needs_transform = true;
                } else if field.default != next.default {
                    steps.push(Step::ChangeField {
                        table: name.to_owned(),
                        field: next.name.clone(),
                        detail: "default changed".to_owned(),
                    });
                    needs_transform = true;
                }
            }
        }
    }
    for (id, field) in &new_fields {
        if old_fields.contains_key(id) {
            continue;
        }
        steps.push(Step::AddField { table: name.to_owned(), field: field.name.clone(), id: *id });
        needs_transform = true;
    }
    if needs_transform {
        steps.push(Step::TransformRows { table: name.to_owned() });
    }

    let old_indexes: BTreeSet<&str> = old.indexes.iter().map(|index| index.name.as_str()).collect();
    let new_indexes: BTreeSet<&str> = new.indexes.iter().map(|index| index.name.as_str()).collect();
    for index in old_indexes.difference(&new_indexes) {
        steps.push(Step::DropIndex { table: name.to_owned(), index: (*index).to_owned() });
    }
    for index in new_indexes.difference(&old_indexes) {
        steps.push(Step::AddIndex { table: name.to_owned(), index: (*index).to_owned() });
    }

    let old_buckets: BTreeSet<&str> = old.buckets.iter().map(|bucket| bucket.name.as_str()).collect();
    let new_buckets: BTreeSet<&str> = new.buckets.iter().map(|bucket| bucket.name.as_str()).collect();
    for bucket in old_buckets.difference(&new_buckets) {
        steps.push(Step::DropBucket { table: name.to_owned(), bucket: (*bucket).to_owned() });
    }
    for bucket in new_buckets.difference(&old_buckets) {
        steps.push(Step::AddBucket { table: name.to_owned(), bucket: (*bucket).to_owned() });
    }

    let old_references: BTreeSet<&str> = old.references.iter().map(|reference| reference.field.as_str()).collect();
    let new_references: BTreeSet<&str> = new.references.iter().map(|reference| reference.field.as_str()).collect();
    for field in old_references.difference(&new_references) {
        steps.push(Step::DropReference { table: name.to_owned(), field: (*field).to_owned() });
    }
    for reference in &new.references {
        if old_references.contains(reference.field.as_str()) {
            continue;
        }
        steps.push(Step::AddReference {
            table: name.to_owned(),
            field: reference.field.clone(),
            target: format!("{}.{}", reference.table, reference.key),
        });
    }
}

fn diff_queue(name: &str, old: &[Job], new: &[Job], steps: &mut Vec<Step>) {
    let old_jobs: BTreeMap<u16, &Job> = old.iter().map(|job| (job.ordinal, job)).collect();
    let new_jobs: BTreeMap<u16, &Job> = new.iter().map(|job| (job.ordinal, job)).collect();
    for (ordinal, job) in &old_jobs {
        match new_jobs.get(ordinal) {
            None => steps.push(Step::DropJob { queue: name.to_owned(), job: job.name.clone() }),
            Some(next) if next.name != job.name => {
                steps.push(Step::DropJob { queue: name.to_owned(), job: job.name.clone() });
                steps.push(Step::AddJob { queue: name.to_owned(), job: next.name.clone() });
            }
            Some(_) => {}
        }
    }
    for (ordinal, job) in &new_jobs {
        if !old_jobs.contains_key(ordinal) {
            steps.push(Step::AddJob { queue: name.to_owned(), job: job.name.clone() });
        }
    }
}

fn tables(modules: &[crate::snapshot::SnapshotModule]) -> BTreeMap<&str, &Table> {
    let mut tables = BTreeMap::new();
    for module in modules {
        for item in &module.schema.items {
            if let Item::Table(table) = item {
                tables.insert(table.name.as_str(), table);
            }
        }
    }
    tables
}

fn queues(modules: &[crate::snapshot::SnapshotModule]) -> BTreeMap<&str, &[Job]> {
    let mut queues = BTreeMap::new();
    for module in modules {
        for item in &module.schema.items {
            if let Item::Queue(queue) = item {
                queues.insert(queue.name.as_str(), queue.jobs.as_slice());
            }
        }
    }
    queues
}

fn render_step(step: &Step) -> String {
    match step {
        Step::CreateTable { table } => format!("        tx.create_table({})?;\n", rust_string(table)),
        Step::DropTable { table } => format!("        tx.drop_table({})?;\n", rust_string(table)),
        Step::AddIndex { table, index } => format!("        tx.rebuild_index({}, {})?;\n", rust_string(table), rust_string(index)),
        Step::DropIndex { table, index } => format!("        tx.drop_index({}, {})?;\n", rust_string(table), rust_string(index)),
        Step::AddBucket { table, bucket } => format!("        tx.create_bucket({}, {})?;\n", rust_string(table), rust_string(bucket)),
        Step::DropBucket { table, bucket } => format!("        tx.drop_bucket({}, {})?;\n", rust_string(table), rust_string(bucket)),
        Step::TransformRows { table } => {
            format!("        tx.transform_rows({}, |_row| ::core::result::Result::Ok(()))?;\n", rust_string(table))
        }
        Step::AddQueue { queue } => format!("        tx.create_queue({})?;\n", rust_string(queue)),
        Step::DropQueue { queue } => format!("        tx.drop_queue({})?;\n", rust_string(queue)),
        Step::AddField { .. }
        | Step::DropField { .. }
        | Step::ChangeField { .. }
        | Step::AddReference { .. }
        | Step::DropReference { .. }
        | Step::AddJob { .. }
        | Step::DropJob { .. } => String::new(),
    }
}

fn pascal_case(name: &str) -> String {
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

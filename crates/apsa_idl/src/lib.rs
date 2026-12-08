pub mod compat;
pub mod diagnostic;
pub mod schema;
pub mod token;

mod syntax;
mod validate;

pub use compat::{Change, ChangeReport, ChangeSeverity, check};
pub use diagnostic::{
    CATALOG, Code, Diagnostic, Entry, Error, Example, Fix, Label, Position, Report, Severity, Span, docs_url, render_skill,
};
pub use schema::{
    Annotation, AnnotationKind, Backing, Bucket, DefaultValue, Enum, EnumVariant, Field, Import, Index, IndexKey, Item, Job, Method, Queue,
    Reference, RenameRule, ReservedId, Schema, Service, Struct, Table, Ty, Union, UnionVariant,
};

fn analyze(source: &str) -> (Option<Schema>, Vec<Report>) {
    match syntax::parse(source) {
        Ok(schema) => {
            let reports = validate::validate(&schema);
            (Some(schema), reports)
        }
        Err(report) => (None, vec![report]),
    }
}

pub fn parse(source: &str) -> Result<Schema, Error> {
    match analyze(source) {
        (Some(schema), reports) if reports.is_empty() => Ok(schema),
        (_, reports) => Err(Error::new(reports, source)),
    }
}

pub fn diagnose(source: &str, file: &str) -> Vec<Diagnostic> {
    let (_, reports) = analyze(source);
    diagnostic::resolve(reports, source, file)
}

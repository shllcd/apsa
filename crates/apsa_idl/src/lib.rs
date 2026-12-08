pub mod compat;
pub mod diagnostic;
pub mod schema;
pub mod token;
pub mod validate;

mod syntax;

pub use compat::{Change, Report, Severity, check};
pub use diagnostic::{Diagnostic, Error, Position};
pub use schema::{
    Annotation, Backing, Bucket, DefaultValue, Enum, EnumVariant, Field, Import, Index, IndexKey, Item, Job, Method, Queue, Reference,
    RenameRule, Schema, Service, Struct, Table, Ty, Union, UnionVariant,
};
pub use validate::validate;

pub fn parse(source: &str) -> Result<Schema, Error> {
    let schema = syntax::parse(source)?;
    validate(&schema)?;
    Ok(schema)
}

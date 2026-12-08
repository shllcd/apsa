use std::fmt;

use crate::Error;
use crate::diagnostic::Position;

#[derive(Clone, Debug, PartialEq)]
pub struct Schema {
    pub namespace: String,
    pub imports: Vec<Import>,
    pub items: Vec<Item>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub path: String,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Struct(Struct),
    Table(Table),
    Enum(Enum),
    Union(Union),
    Service(Service),
    Queue(Queue),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub id: u16,
    pub name: String,
    pub ty: Ty,
    pub default: Option<DefaultValue>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Bool,
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Uuid,
    Time,
    Bytes,
    Str { max: Option<u64> },
    List(Box<Ty>),
    Vec { item: Box<Ty>, max: Option<u64> },
    Map { key: Box<Ty>, value: Box<Ty> },
    Named { name: String, args: Vec<Ty> },
    Optional(Box<Ty>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DefaultValue {
    Bool(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Enum(String),
    Default,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Annotation {
    Idempotent,
    Deprecated { reason: Option<String> },
    RenameAll { rule: RenameRule },
    Retries { max_retries: u32 },
    Dedup { field: String },
    Lease { lease_ms: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenameRule {
    CamelCase,
    PascalCase,
    SnakeCase,
    ScreamingSnakeCase,
    KebabCase,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Struct {
    pub name: String,
    pub fields: Vec<Field>,
    pub reserved: Vec<u16>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    pub primary_key: String,
    pub fields: Vec<Field>,
    pub reserved: Vec<u16>,
    pub references: Vec<Reference>,
    pub indexes: Vec<Index>,
    pub buckets: Vec<Bucket>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub field: String,
    pub table: String,
    pub key: String,
    pub is_cascade: bool,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub name: String,
    pub keys: Vec<IndexKey>,
    pub is_unique: bool,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexKey {
    pub field: String,
    pub is_multi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bucket {
    pub name: String,
    pub key: String,
    pub max_bytes: Option<u64>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enum {
    pub name: String,
    pub backing: Backing,
    pub variants: Vec<EnumVariant>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backing {
    U8,
    U16,
    U32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumVariant {
    pub name: String,
    pub value: u32,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Union {
    pub name: String,
    pub variants: Vec<UnionVariant>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnionVariant {
    pub id: u16,
    pub name: String,
    pub fields: Vec<Field>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub name: String,
    pub methods: Vec<Method>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Method {
    pub name: String,
    pub ordinal: u16,
    pub input: Ty,
    pub output: Ty,
    pub throws: Option<Ty>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Queue {
    pub name: String,
    pub jobs: Vec<Job>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub name: String,
    pub ordinal: u16,
    pub fields: Vec<Field>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    pub position: Position,
}

impl Schema {
    pub fn parse(source: &str) -> Result<Self, Error> {
        crate::parse(source)
    }

    pub fn item(&self, name: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.name() == name)
    }

    pub fn structure(&self, name: &str) -> Option<&Struct> {
        match self.item(name) {
            Some(Item::Struct(structure)) => Some(structure),
            _ => None,
        }
    }

    pub fn table(&self, name: &str) -> Option<&Table> {
        match self.item(name) {
            Some(Item::Table(table)) => Some(table),
            _ => None,
        }
    }

    pub fn union(&self, name: &str) -> Option<&Union> {
        match self.item(name) {
            Some(Item::Union(union)) => Some(union),
            _ => None,
        }
    }
}

impl Item {
    pub fn name(&self) -> &str {
        match self {
            Self::Struct(structure) => &structure.name,
            Self::Table(table) => &table.name,
            Self::Enum(enumeration) => &enumeration.name,
            Self::Union(union) => &union.name,
            Self::Service(service) => &service.name,
            Self::Queue(queue) => &queue.name,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Struct(_) => "struct",
            Self::Table(_) => "table",
            Self::Enum(_) => "enum",
            Self::Union(_) => "union",
            Self::Service(_) => "service",
            Self::Queue(_) => "queue",
        }
    }

    pub fn position(&self) -> Position {
        match self {
            Self::Struct(structure) => structure.position,
            Self::Table(table) => table.position,
            Self::Enum(enumeration) => enumeration.position,
            Self::Union(union) => union.position,
            Self::Service(service) => service.position,
            Self::Queue(queue) => queue.position,
        }
    }
}

impl Ty {
    pub fn is_optional(&self) -> bool {
        matches!(self, Self::Optional(_))
    }
}

impl Annotation {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Idempotent => "idempotent",
            Self::Deprecated { .. } => "deprecated",
            Self::RenameAll { .. } => "rename_all",
            Self::Retries { .. } => "retries",
            Self::Dedup { .. } => "dedup",
            Self::Lease { .. } => "lease",
        }
    }
}

impl RenameRule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CamelCase => "camelCase",
            Self::PascalCase => "PascalCase",
            Self::SnakeCase => "snake_case",
            Self::ScreamingSnakeCase => "SCREAMING_SNAKE_CASE",
            Self::KebabCase => "kebab-case",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "camelCase" => Self::CamelCase,
            "PascalCase" => Self::PascalCase,
            "snake_case" => Self::SnakeCase,
            "SCREAMING_SNAKE_CASE" => Self::ScreamingSnakeCase,
            "kebab-case" => Self::KebabCase,
            _ => return None,
        })
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool => formatter.write_str("bool"),
            Self::U8 => formatter.write_str("u8"),
            Self::U16 => formatter.write_str("u16"),
            Self::U32 => formatter.write_str("u32"),
            Self::U64 => formatter.write_str("u64"),
            Self::I8 => formatter.write_str("i8"),
            Self::I16 => formatter.write_str("i16"),
            Self::I32 => formatter.write_str("i32"),
            Self::I64 => formatter.write_str("i64"),
            Self::F32 => formatter.write_str("f32"),
            Self::F64 => formatter.write_str("f64"),
            Self::Uuid => formatter.write_str("uuid"),
            Self::Time => formatter.write_str("time"),
            Self::Bytes => formatter.write_str("bytes"),
            Self::Str { max: None } => formatter.write_str("string"),
            Self::Str { max: Some(max) } => write!(formatter, "str(max={max})"),
            Self::List(item) => write!(formatter, "[{item}]"),
            Self::Vec { item, max: None } => write!(formatter, "vec<{item}>"),
            Self::Vec { item, max: Some(max) } => write!(formatter, "vec<{item}, max={max}>"),
            Self::Map { key, value } => write!(formatter, "{{{key}: {value}}}"),
            Self::Named { name, args } if args.is_empty() => formatter.write_str(name),
            Self::Named { name, args } => {
                write!(formatter, "{name}<")?;
                for (index, arg) in args.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(", ")?;
                    }
                    write!(formatter, "{arg}")?;
                }
                formatter.write_str(">")
            }
            Self::Optional(inner) => write!(formatter, "{inner}?"),
        }
    }
}

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::diagnostic::Span;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Schema {
    pub namespace: String,
    #[serde(skip)]
    pub namespace_span: Span,
    pub imports: Vec<Import>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Import {
    pub path: String,
    #[serde(skip)]
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Struct(Struct),
    Table(Table),
    Enum(Enum),
    Union(Union),
    Service(Service),
    Queue(Queue),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub id: u16,
    pub name: String,
    pub ty: Ty,
    pub default: Option<DefaultValue>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub id_span: Span,
    #[serde(skip)]
    pub name_span: Span,
    #[serde(skip)]
    pub ty_span: Span,
    #[serde(skip)]
    pub default_span: Option<Span>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    Str {
        max: Option<u64>,
        #[serde(skip)]
        span: Span,
    },
    List(Box<Ty>),
    Vec {
        item: Box<Ty>,
        max: Option<u64>,
        #[serde(skip)]
        span: Span,
    },
    Map {
        key: Box<Ty>,
        value: Box<Ty>,
    },
    Named {
        name: String,
        args: Vec<Ty>,
        #[serde(skip)]
        span: Span,
    },
    Optional {
        inner: Box<Ty>,
        #[serde(skip)]
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DefaultValue {
    Bool(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Enum(String),
    Default,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Annotation {
    pub kind: AnnotationKind,
    #[serde(skip)]
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnnotationKind {
    Idempotent,
    Deprecated { reason: Option<String> },
    RenameAll { rule: RenameRule },
    Retries { max_retries: u32 },
    Dedup { field: String },
    Lease { lease_ms: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RenameRule {
    CamelCase,
    PascalCase,
    SnakeCase,
    ScreamingSnakeCase,
    KebabCase,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Struct {
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<Field>,
    pub reserved: Vec<ReservedId>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub keyword_span: Span,
    #[serde(skip)]
    pub name_span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub name: String,
    pub primary_key: String,
    pub fields: Vec<Field>,
    pub reserved: Vec<ReservedId>,
    pub references: Vec<Reference>,
    pub indexes: Vec<Index>,
    pub buckets: Vec<Bucket>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub keyword_span: Span,
    #[serde(skip)]
    pub name_span: Span,
    #[serde(skip)]
    pub primary_key_span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservedId {
    pub value: u16,
    #[serde(skip)]
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    pub field: String,
    pub table: String,
    pub key: String,
    pub is_cascade: bool,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub field_span: Span,
    #[serde(skip)]
    pub table_span: Span,
    #[serde(skip)]
    pub key_span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    pub name: String,
    pub keys: Vec<IndexKey>,
    pub is_unique: bool,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub name_span: Span,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexKey {
    pub field: String,
    pub is_multi: bool,
    #[serde(skip)]
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bucket {
    pub name: String,
    pub key: String,
    pub max_bytes: Option<u64>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub name_span: Span,
    #[serde(skip)]
    pub key_span: Span,
    #[serde(skip)]
    pub max_span: Option<Span>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Enum {
    pub name: String,
    pub backing: Backing,
    pub variants: Vec<EnumVariant>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub keyword_span: Span,
    #[serde(skip)]
    pub name_span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backing {
    U8,
    U16,
    U32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnumVariant {
    pub name: String,
    pub value: u32,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub name_span: Span,
    #[serde(skip)]
    pub value_span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Union {
    pub name: String,
    pub variants: Vec<UnionVariant>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub keyword_span: Span,
    #[serde(skip)]
    pub name_span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnionVariant {
    pub id: u16,
    pub name: String,
    pub fields: Vec<Field>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub id_span: Span,
    #[serde(skip)]
    pub name_span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Service {
    pub name: String,
    pub methods: Vec<Method>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub keyword_span: Span,
    #[serde(skip)]
    pub name_span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Method {
    pub name: String,
    pub ordinal: u16,
    pub input: Ty,
    pub output: Ty,
    pub throws: Option<Ty>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub name_span: Span,
    #[serde(skip)]
    pub ordinal_span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Queue {
    pub name: String,
    pub jobs: Vec<Job>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub keyword_span: Span,
    #[serde(skip)]
    pub name_span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub name: String,
    pub ordinal: u16,
    pub fields: Vec<Field>,
    pub annotations: Vec<Annotation>,
    pub doc: Option<String>,
    #[serde(skip)]
    pub span: Span,
    #[serde(skip)]
    pub name_span: Span,
    #[serde(skip)]
    pub ordinal_span: Span,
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

    pub fn span(&self) -> Span {
        match self {
            Self::Struct(structure) => structure.span,
            Self::Table(table) => table.span,
            Self::Enum(enumeration) => enumeration.span,
            Self::Union(union) => union.span,
            Self::Service(service) => service.span,
            Self::Queue(queue) => queue.span,
        }
    }

    pub fn name_span(&self) -> Span {
        match self {
            Self::Struct(structure) => structure.name_span,
            Self::Table(table) => table.name_span,
            Self::Enum(enumeration) => enumeration.name_span,
            Self::Union(union) => union.name_span,
            Self::Service(service) => service.name_span,
            Self::Queue(queue) => queue.name_span,
        }
    }
}

impl Ty {
    pub fn is_optional(&self) -> bool {
        matches!(self, Self::Optional { .. })
    }

    pub fn span(&self) -> Option<Span> {
        match self {
            Self::Str { span, .. } | Self::Vec { span, .. } | Self::Named { span, .. } | Self::Optional { span, .. } => Some(*span),
            _ => None,
        }
    }
}

impl PartialEq for Ty {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool, Self::Bool)
            | (Self::U8, Self::U8)
            | (Self::U16, Self::U16)
            | (Self::U32, Self::U32)
            | (Self::U64, Self::U64)
            | (Self::I8, Self::I8)
            | (Self::I16, Self::I16)
            | (Self::I32, Self::I32)
            | (Self::I64, Self::I64)
            | (Self::F32, Self::F32)
            | (Self::F64, Self::F64)
            | (Self::Uuid, Self::Uuid)
            | (Self::Time, Self::Time)
            | (Self::Bytes, Self::Bytes) => true,
            (Self::Str { max: left, .. }, Self::Str { max: right, .. }) => left == right,
            (Self::List(left), Self::List(right)) => left == right,
            (Self::Vec { item: left, max: left_max, .. }, Self::Vec { item: right, max: right_max, .. }) => {
                left == right && left_max == right_max
            }
            (Self::Map { key: left_key, value: left_value }, Self::Map { key: right_key, value: right_value }) => {
                left_key == right_key && left_value == right_value
            }
            (Self::Named { name: left, args: left_args, .. }, Self::Named { name: right, args: right_args, .. }) => {
                left == right && left_args == right_args
            }
            (Self::Optional { inner: left, .. }, Self::Optional { inner: right, .. }) => left == right,
            _ => false,
        }
    }
}

impl Eq for Ty {}

impl PartialEq for IndexKey {
    fn eq(&self, other: &Self) -> bool {
        self.field == other.field && self.is_multi == other.is_multi
    }
}

impl Eq for IndexKey {}

impl Annotation {
    pub fn name(&self) -> &'static str {
        self.kind.name()
    }
}

impl AnnotationKind {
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

impl PartialEq for Annotation {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

impl Eq for Annotation {}

impl std::hash::Hash for Annotation {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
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
            Self::Str { max: None, .. } => formatter.write_str("string"),
            Self::Str { max: Some(max), .. } => write!(formatter, "str(max={max})"),
            Self::List(item) => write!(formatter, "[{item}]"),
            Self::Vec { item, max: None, .. } => write!(formatter, "vec<{item}>"),
            Self::Vec { item, max: Some(max), .. } => write!(formatter, "vec<{item}, max={max}>"),
            Self::Map { key, value } => write!(formatter, "{{{key}: {value}}}"),
            Self::Named { name, args, .. } if args.is_empty() => formatter.write_str(name),
            Self::Named { name, args, .. } => {
                write!(formatter, "{name}<")?;
                for (index, arg) in args.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(", ")?;
                    }
                    write!(formatter, "{arg}")?;
                }
                formatter.write_str(">")
            }
            Self::Optional { inner, .. } => write!(formatter, "{inner}?"),
        }
    }
}

impl Backing {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
        }
    }

    pub fn maximum(self) -> u32 {
        match self {
            Self::U8 => u32::from(u8::MAX),
            Self::U16 => u32::from(u16::MAX),
            Self::U32 => u32::MAX,
        }
    }
}

pub fn reserved_ids(reserved: &[ReservedId]) -> Vec<u16> {
    reserved.iter().map(|id| id.value).collect()
}

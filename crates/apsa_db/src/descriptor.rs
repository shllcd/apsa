use crate::queue::Priority;

pub const STORE_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaDescriptor {
    pub name: &'static str,
    pub format_version: u32,
    pub latest_migration: u64,
    pub tables: &'static [TableDescriptor],
    pub queues: &'static [QueueDescriptor],
}

impl SchemaDescriptor {
    #[must_use]
    pub fn table(&self, name: &str) -> Option<&'static TableDescriptor> {
        self.tables.iter().find(|table| table.name == name)
    }

    #[must_use]
    pub fn queue(&self, name: &str) -> Option<&'static QueueDescriptor> {
        self.queues.iter().find(|queue| queue.name == name)
    }

    #[must_use]
    pub fn table_by_index(&self, position: usize) -> Option<&'static TableDescriptor> {
        self.tables.get(position)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableDescriptor {
    pub name: &'static str,
    pub primary_key: u32,
    pub fields: &'static [FieldDescriptor],
    pub indexes: &'static [IndexDescriptor],
    pub buckets: &'static [BucketDescriptor],
    pub references: &'static [ReferenceDescriptor],
}

impl TableDescriptor {
    #[must_use]
    pub fn field(&self, id: u32) -> Option<&'static FieldDescriptor> {
        self.fields.iter().find(|field| field.id == id)
    }

    #[must_use]
    pub fn primary_field(&self) -> Option<&'static FieldDescriptor> {
        self.field(self.primary_key)
    }

    #[must_use]
    pub fn index(&self, name: &str) -> Option<&'static IndexDescriptor> {
        self.indexes.iter().find(|index| index.name == name)
    }

    #[must_use]
    pub fn bucket(&self, name: &str) -> Option<&'static BucketDescriptor> {
        self.buckets.iter().find(|bucket| bucket.name == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldDescriptor {
    pub id: u32,
    pub name: &'static str,
    pub kind: FieldKind,
    pub is_optional: bool,
    pub default: Option<&'static [u8]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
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
    Str,
    Enum,
    Struct,
    Optional(&'static FieldKind),
    List(&'static FieldKind),
    Vec(&'static FieldKind),
    Map(&'static FieldKind, &'static FieldKind),
}

impl FieldKind {
    #[must_use]
    pub fn is_orderable(&self) -> bool {
        match self {
            Self::Bool
            | Self::U8
            | Self::U16
            | Self::U32
            | Self::U64
            | Self::I8
            | Self::I16
            | Self::I32
            | Self::I64
            | Self::F32
            | Self::F64
            | Self::Uuid
            | Self::Time
            | Self::Bytes
            | Self::Str
            | Self::Enum => true,
            Self::Optional(inner) => inner.is_orderable(),
            Self::List(_) | Self::Vec(_) | Self::Map(_, _) | Self::Struct => false,
        }
    }

    #[must_use]
    pub fn is_multi(&self) -> bool {
        matches!(self, Self::List(_) | Self::Vec(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexDescriptor {
    pub name: &'static str,
    pub keys: &'static [IndexKeyDescriptor],
    pub is_unique: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexKeyDescriptor {
    pub field: u32,
    pub is_multi: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BucketDescriptor {
    pub name: &'static str,
    pub key: u32,
    pub max_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceDescriptor {
    pub field: u32,
    pub table: &'static str,
    pub key: &'static str,
    pub cascade: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueDescriptor {
    pub name: &'static str,
    pub jobs: &'static [JobDescriptor],
}

impl QueueDescriptor {
    #[must_use]
    pub fn job(&self, ordinal: u16) -> Option<&'static JobDescriptor> {
        self.jobs.iter().find(|job| job.ordinal == ordinal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobDescriptor {
    pub queue: &'static str,
    pub job: &'static str,
    pub ordinal: u16,
    pub priority: Priority,
    pub lease_ms: u64,
    pub max_retries: u32,
    pub backoff_ms: u64,
    pub max_backoff_ms: u64,
    pub dedup_field: Option<u32>,
}

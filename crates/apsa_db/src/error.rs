use redb::{CommitError, CompactionError, DatabaseError, SavepointError, SetDurabilityError, TableError, TransactionError};

#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    #[error("row not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(ConflictKind),
    #[error("schema drift detected: {reason}")]
    SchemaDrift { reason: String },
    #[error("invalid input: {reason}")]
    InvalidInput { reason: String },
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("store is read-only")]
    ReadOnly,
    #[error("write timed out")]
    WriteTimeout,
    #[error("write closure panicked")]
    Panicked,
    #[error("migration error: {reason}")]
    Migration { reason: String },
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConflictKind {
    #[error("duplicate primary key in table `{table}`")]
    DuplicatePrimaryKey { table: String },
    #[error("unique index `{index}` on table `{table}` is already occupied")]
    UniqueViolation { table: String, index: String },
}

#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum StorageError {
    #[error("i/o error: {0}")]
    Io(std::sync::Arc<std::io::Error>),
    #[error("database corruption: {reason}")]
    Corruption { reason: String },
    #[error("unsupported store format: {reason}")]
    UnsupportedFormat { reason: String },
    #[error("database file is locked")]
    Locked,
    #[error("store is closed")]
    Closed,
    #[error("writer thread stopped")]
    WriterStopped,
    #[error("backup failed: {reason}")]
    Backup { reason: String },
    #[error("reflink is not supported on this filesystem")]
    BackupUnsupported,
}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(std::sync::Arc::new(error))
    }
}

impl From<DatabaseError> for StorageError {
    fn from(error: DatabaseError) -> Self {
        match error {
            DatabaseError::DatabaseAlreadyOpen => Self::Locked,
            DatabaseError::UpgradeRequired(version) => {
                Self::UnsupportedFormat { reason: format!("redb file format {version} needs an upgrade") }
            }
            DatabaseError::Storage(inner) => Self::from(inner),
            other => Self::Corruption { reason: other.to_string() },
        }
    }
}

impl From<redb::StorageError> for StorageError {
    fn from(error: redb::StorageError) -> Self {
        match error {
            redb::StorageError::Io(inner) => Self::Io(std::sync::Arc::new(inner)),
            other => Self::Corruption { reason: other.to_string() },
        }
    }
}

impl From<TransactionError> for StorageError {
    fn from(error: TransactionError) -> Self {
        match error {
            TransactionError::Storage(inner) => Self::from(inner),
            other => Self::Corruption { reason: other.to_string() },
        }
    }
}

impl From<TableError> for StorageError {
    fn from(error: TableError) -> Self {
        match error {
            TableError::Storage(inner) => Self::from(inner),
            other => Self::Corruption { reason: other.to_string() },
        }
    }
}

impl From<CommitError> for StorageError {
    fn from(error: CommitError) -> Self {
        match error {
            CommitError::Storage(inner) => Self::from(inner),
            other => Self::Corruption { reason: other.to_string() },
        }
    }
}

impl From<CompactionError> for StorageError {
    fn from(error: CompactionError) -> Self {
        Self::Corruption { reason: error.to_string() }
    }
}

impl From<SavepointError> for StorageError {
    fn from(error: SavepointError) -> Self {
        Self::Corruption { reason: error.to_string() }
    }
}

impl From<SetDurabilityError> for StorageError {
    fn from(error: SetDurabilityError) -> Self {
        Self::Corruption { reason: error.to_string() }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Storage(StorageError::Io(error.into()))
    }
}

impl From<StorageError> for std::io::Error {
    fn from(error: StorageError) -> Self {
        match error {
            StorageError::Io(inner) => std::io::Error::new(inner.kind(), inner.to_string()),
            other => std::io::Error::other(other.to_string()),
        }
    }
}

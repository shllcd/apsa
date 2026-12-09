use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CliError {
    #[error(transparent)]
    Build(#[from] apsa_build::BuildError),
    #[error(transparent)]
    Channel(#[from] apsa::ChannelError),
    #[error(transparent)]
    Database(#[from] apsa::db::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Rpc(#[from] apsa::RpcError),
    #[error(transparent)]
    Wire(#[from] apsa::WireError),
    #[error("invalid endpoint `{endpoint}`: {reason}")]
    Endpoint { endpoint: String, reason: String },
    #[error("invalid migration name `{0}`; use lowercase letters, digits and underscores")]
    MigrationName(String),
    #[error("no schema files found under {0}")]
    NoSchema(PathBuf),
    #[error("migration version {0} is registered more than once")]
    DuplicateMigration(u64),
    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, CliError>;

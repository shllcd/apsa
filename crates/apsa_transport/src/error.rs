use std::io;
use std::path::PathBuf;

use apsa_core::{BoxError, Code, RpcError, TaskFailure};

#[cfg(feature = "tls")]
use crate::tls::TlsError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ChannelError {
    #[error("cannot connect to {endpoint}: {source}")]
    Connect { endpoint: String, source: BoxError },
    #[cfg(feature = "tls")]
    #[error(transparent)]
    Tls(#[from] TlsError),
    #[error("TLS configuration does not match the endpoint")]
    TlsMisuse,
    #[error("invalid endpoint {endpoint}: {reason}")]
    InvalidEndpoint { endpoint: String, reason: &'static str },
    #[error("the endpoint is not supported on this platform")]
    UnsupportedPlatform,
}

impl From<ChannelError> for RpcError {
    fn from(error: ChannelError) -> Self {
        Self::new(Code::Unavailable, error.to_string())
    }
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ServerError {
    #[error("cannot bind {addr}: {source}")]
    Bind { addr: String, source: io::Error },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[cfg(feature = "tls")]
    #[error(transparent)]
    Tls(#[from] TlsError),
    #[error("TLS is configured but no TCP listener uses it")]
    TlsUnused,
    #[error("socket path {path} is occupied by a file that is not a socket")]
    SocketPathOccupied { path: PathBuf },
    #[error("the server has no listeners")]
    NoListener,
    #[error("{0:?}")]
    Tasks(Vec<TaskFailure>),
}

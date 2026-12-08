use std::any::type_name;
use std::fmt;

pub use apsa_wire::Code;
use apsa_wire::WireErrorResponse;
use bytes::Bytes;

pub type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct RpcError {
    code: Code,
    message: String,
    retry_after_ms: Option<u64>,
    detail_type: Option<String>,
    detail_payload: Option<Bytes>,
}

impl RpcError {
    #[must_use]
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), retry_after_ms: None, detail_type: None, detail_payload: None }
    }

    #[must_use]
    pub fn with_retry_after_ms(self, retry_after_ms: u64) -> Self {
        Self { retry_after_ms: Some(retry_after_ms), ..self }
    }

    #[must_use]
    pub fn with_detail<T: apsa_codec::Encode>(self, detail: &T) -> Self {
        Self { detail_type: Some(type_name::<T>().to_owned()), detail_payload: Some(Bytes::from(apsa_codec::to_vec(detail))), ..self }
    }

    pub fn detail<T: for<'de> apsa_codec::Decode<'de>>(&self) -> Result<T, DetailError> {
        let expected = type_name::<T>();
        let actual = self.detail_type.as_deref().ok_or(DetailError::Missing)?;
        if actual != expected {
            return Err(DetailError::TypeMismatch { expected, actual: actual.to_owned() });
        }
        let payload = self.detail_payload.as_deref().ok_or(DetailError::Missing)?;
        apsa_codec::from_slice(payload).map_err(DetailError::Codec)
    }

    #[must_use]
    pub fn code(&self) -> Code {
        self.code
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    #[must_use]
    pub fn retry_after_ms(&self) -> Option<u64> {
        self.retry_after_ms
    }

    #[must_use]
    pub fn detail_type(&self) -> Option<&str> {
        self.detail_type.as_deref()
    }

    #[must_use]
    pub fn detail_payload(&self) -> Option<&Bytes> {
        self.detail_payload.as_ref()
    }

    #[must_use]
    pub fn to_wire(&self) -> WireErrorResponse {
        WireErrorResponse {
            code: self.code,
            message: self.message.clone(),
            retry_after_ms: self.retry_after_ms,
            detail_type: self.detail_type.clone(),
            detail_payload: self.detail_payload.clone(),
        }
    }
}

impl From<WireErrorResponse> for RpcError {
    fn from(error: WireErrorResponse) -> Self {
        Self {
            code: error.code,
            message: error.message,
            retry_after_ms: error.retry_after_ms,
            detail_type: error.detail_type,
            detail_payload: error.detail_payload,
        }
    }
}

impl From<apsa_wire::Error> for RpcError {
    fn from(error: apsa_wire::Error) -> Self {
        Self::new(error.code(), error.to_string())
    }
}

impl From<apsa_codec::Error> for RpcError {
    fn from(error: apsa_codec::Error) -> Self {
        Self::new(Code::Protocol, error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DetailError {
    #[error("no detail attached")]
    Missing,
    #[error("detail type is {actual}, expected {expected}")]
    TypeMismatch { expected: &'static str, actual: String },
    #[error(transparent)]
    Codec(#[from] apsa_codec::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError<E> {
    Domain(E),
    Rpc(RpcError),
}

impl<E> CallError<E> {
    #[must_use]
    pub fn domain(&self) -> Option<&E> {
        match self {
            Self::Domain(error) => Some(error),
            Self::Rpc(_) => None,
        }
    }

    #[must_use]
    pub fn rpc(&self) -> Option<&RpcError> {
        match self {
            Self::Domain(_) => None,
            Self::Rpc(error) => Some(error),
        }
    }

    #[must_use]
    pub fn into_domain(self) -> Option<E> {
        match self {
            Self::Domain(error) => Some(error),
            Self::Rpc(_) => None,
        }
    }

    #[must_use]
    pub fn into_rpc(self) -> Option<RpcError> {
        match self {
            Self::Domain(_) => None,
            Self::Rpc(error) => Some(error),
        }
    }

    pub fn map_domain<F, U>(self, map: F) -> CallError<U>
    where
        F: FnOnce(E) -> U,
    {
        match self {
            Self::Domain(error) => CallError::Domain(map(error)),
            Self::Rpc(error) => CallError::Rpc(error),
        }
    }
}

impl<E> From<RpcError> for CallError<E> {
    fn from(error: RpcError) -> Self {
        Self::Rpc(error)
    }
}

impl<E: fmt::Display> fmt::Display for CallError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Domain(error) => error.fmt(f),
            Self::Rpc(error) => error.fmt(f),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for CallError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(error) => Some(error),
            Self::Rpc(error) => Some(error),
        }
    }
}

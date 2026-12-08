use apsa_core::Code;
use apsa_wire::WireErrorResponse;

use crate::status::Status;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum HttpError {
    #[error("malformed HTTP head")]
    MalformedHead,
    #[error("HTTP head exceeds the {max_head_bytes}-byte limit")]
    HeadTooLarge { max_head_bytes: usize },
    #[error("HTTP head has {count} headers, at most {max_headers_count} allowed")]
    TooManyHeaders { count: usize, max_headers_count: usize },
    #[error("HTTP head header bytes {bytes} exceed the {max_headers_bytes}-byte limit")]
    HeadersTooLarge { bytes: usize, max_headers_bytes: usize },
    #[error("method {method} is not allowed")]
    MethodNotAllowed { method: String },
    #[error("unsupported HTTP version")]
    UnsupportedVersion,
    #[error("unsupported media type {media_type}")]
    UnsupportedMediaType { media_type: String },
    #[error("missing host header")]
    MissingHost,
    #[error("missing content-length header")]
    MissingLength,
    #[error("invalid content-length header")]
    InvalidLength,
    #[error("unexpected expect header")]
    UnexpectedExpect,
    #[error("body of {length_bytes} bytes exceeds the {max_message_bytes}-byte limit")]
    BodyTooLarge { length_bytes: usize, max_message_bytes: usize },
    #[error("body ended after {actual_bytes} of the declared {expected_bytes} bytes")]
    ShortBody { expected_bytes: usize, actual_bytes: usize },
    #[error("invalid request id")]
    InvalidRequestId,
    #[error("invalid metadata")]
    InvalidMetadata,
    #[error("unsupported protocol version {version}")]
    ProtocolMismatch { version: String },
    #[error("invalid route {target}")]
    InvalidRoute { target: String },
    #[error("path and envelope disagree")]
    RouteMismatch,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl HttpError {
    #[must_use]
    pub fn status(&self) -> Status {
        match self {
            Self::MalformedHead | Self::InvalidLength | Self::MissingHost | Self::InvalidRequestId | Self::InvalidMetadata => {
                Status::BAD_REQUEST
            }
            Self::HeadTooLarge { .. } | Self::TooManyHeaders { .. } | Self::HeadersTooLarge { .. } | Self::BodyTooLarge { .. } => {
                Status::PAYLOAD_TOO_LARGE
            }
            Self::MethodNotAllowed { .. } => Status::METHOD_NOT_ALLOWED,
            Self::UnsupportedVersion => Status::HTTP_VERSION_NOT_SUPPORTED,
            Self::UnsupportedMediaType { .. } | Self::ProtocolMismatch { .. } => Status::UNSUPPORTED_MEDIA_TYPE,
            Self::MissingLength => Status::LENGTH_REQUIRED,
            Self::UnexpectedExpect => Status::EXPECTATION_FAILED,
            Self::ShortBody { .. } => Status::BAD_REQUEST,
            Self::InvalidRoute { .. } | Self::RouteMismatch => Status::BAD_REQUEST,
            Self::Io(_) => Status::INTERNAL_SERVER_ERROR,
        }
    }

    #[must_use]
    pub fn code(&self) -> Code {
        match self {
            Self::HeadTooLarge { .. } | Self::TooManyHeaders { .. } | Self::HeadersTooLarge { .. } | Self::BodyTooLarge { .. } => {
                Code::ResourceExhausted
            }
            Self::MethodNotAllowed { .. } => Code::Unimplemented,
            Self::UnsupportedVersion | Self::UnsupportedMediaType { .. } | Self::ProtocolMismatch { .. } => Code::UnsupportedFormat,
            Self::MissingHost
            | Self::MissingLength
            | Self::InvalidLength
            | Self::UnexpectedExpect
            | Self::ShortBody { .. }
            | Self::InvalidRequestId
            | Self::InvalidMetadata
            | Self::InvalidRoute { .. } => Code::InvalidArgument,
            Self::MalformedHead | Self::RouteMismatch => Code::Protocol,
            Self::Io(_) => Code::Internal,
        }
    }

    #[must_use]
    pub fn to_wire(&self) -> WireErrorResponse {
        WireErrorResponse::new(self.code(), self.to_string())
    }
}

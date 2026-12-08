use crate::Code;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Codec(#[from] apsa_codec::Error),
    #[error("frame length {length_bytes} is below the {header_bytes}-byte header")]
    FrameTooShort { length_bytes: usize, header_bytes: usize },
    #[error("frame length {length_bytes} does not fit the wire representation")]
    FrameLengthOverflow { length_bytes: usize },
    #[error("frame of {length_bytes} bytes exceeds the {max_frame_bytes}-byte limit")]
    FrameTooLarge { length_bytes: usize, max_frame_bytes: usize },
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u8),
    #[error("unknown frame kind {0}")]
    InvalidKind(u8),
    #[error("header count {count} exceeds the {max_headers_count}-header limit")]
    TooManyHeaders { count: usize, max_headers_count: usize },
    #[error("header bytes {bytes} exceed the {max_headers_bytes}-byte limit")]
    HeadersTooLarge { bytes: usize, max_headers_bytes: usize },
    #[error("invalid header name")]
    InvalidHeaderName,
    #[error("invalid header value")]
    InvalidHeaderValue,
    #[error("detail type is {len_bytes} bytes, at most {max_bytes} allowed")]
    DetailTypeTooLong { len_bytes: usize, max_bytes: usize },
    #[error("unknown response body tag {0}")]
    InvalidResponseTag(u8),
}

impl Error {
    #[must_use]
    pub fn code(&self) -> Code {
        match self {
            Self::FrameTooLarge { .. } | Self::TooManyHeaders { .. } | Self::HeadersTooLarge { .. } => Code::ResourceExhausted,
            Self::InvalidHeaderName | Self::InvalidHeaderValue | Self::DetailTypeTooLong { .. } => Code::InvalidArgument,
            Self::UnsupportedVersion(_) => Code::UnsupportedFormat,
            Self::Codec(_)
            | Self::FrameTooShort { .. }
            | Self::FrameLengthOverflow { .. }
            | Self::InvalidKind(_)
            | Self::InvalidResponseTag(_) => Code::Protocol,
        }
    }
}

pub(crate) fn into_codec_error(error: Error) -> apsa_codec::Error {
    match error {
        Error::Codec(error) => error,
        _ => apsa_codec::Error::Custom("apsa_wire"),
    }
}

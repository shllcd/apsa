use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Eof,
    TrailingBytes { remaining_bytes: usize },
    VarintOverflow,
    ZeroValue,
    InvalidBool(u8),
    InvalidUtf8,
    InvalidTimestampMs,
    LengthExceedsRemaining { declared_bytes: usize, remaining_bytes: usize },
    UnknownVariant { ty: &'static str, index: u32 },
    UnexpectedPayload { ty: &'static str, index: u32 },
    MissingPayload { ty: &'static str, index: u32 },
    Custom(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Eof => f.write_str("unexpected end of input"),
            Self::TrailingBytes { remaining_bytes } => write!(f, "{remaining_bytes} trailing bytes after the value"),
            Self::VarintOverflow => f.write_str("varint does not fit its type"),
            Self::ZeroValue => f.write_str("expected a non-zero integer"),
            Self::InvalidBool(byte) => write!(f, "invalid bool byte {byte:#04x}"),
            Self::InvalidUtf8 => f.write_str("invalid utf-8 in string"),
            Self::InvalidTimestampMs => f.write_str("timestamp out of range"),
            Self::LengthExceedsRemaining { declared_bytes, remaining_bytes } => {
                write!(f, "declared {declared_bytes} bytes but only {remaining_bytes} remain")
            }
            Self::UnknownVariant { ty, index } => write!(f, "unknown variant {index} of `{ty}`"),
            Self::UnexpectedPayload { ty, index } => write!(f, "unit variant {index} of `{ty}` carries a payload"),
            Self::MissingPayload { ty, index } => write!(f, "variant {index} of `{ty}` lacks its payload"),
            Self::Custom(message) => f.write_str(message),
        }
    }
}

impl core::error::Error for Error {}

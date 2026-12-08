use apsa_codec::wire::{Reader, Writer};
use apsa_codec::{Decode, Encode, Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[repr(u8)]
pub enum Code {
    InvalidArgument = 1,
    Unauthenticated = 2,
    PermissionDenied = 3,
    NotFound = 4,
    AlreadyExists = 5,
    Unavailable = 6,
    DeadlineExceeded = 7,
    UnsupportedFormat = 8,
    Protocol = 9,
    Internal = 10,
    Unimplemented = 11,
    ResourceExhausted = 12,
}

impl Code {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::InvalidArgument,
            2 => Self::Unauthenticated,
            3 => Self::PermissionDenied,
            4 => Self::NotFound,
            5 => Self::AlreadyExists,
            6 => Self::Unavailable,
            7 => Self::DeadlineExceeded,
            8 => Self::UnsupportedFormat,
            9 => Self::Protocol,
            11 => Self::Unimplemented,
            12 => Self::ResourceExhausted,
            _ => Self::Internal,
        }
    }
}

impl Encode for Code {
    fn encode(&self, w: &mut Writer) {
        w.byte(self.as_u8());
    }
}

impl Decode<'_> for Code {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        r.byte().map(Self::from_u8)
    }
}

impl From<Code> for u8 {
    fn from(code: Code) -> Self {
        code.as_u8()
    }
}

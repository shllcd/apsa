use apsa_core::Code;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Status(u16);

impl Status {
    pub const OK: Self = Self(200);
    pub const BAD_REQUEST: Self = Self(400);
    pub const UNAUTHORIZED: Self = Self(401);
    pub const FORBIDDEN: Self = Self(403);
    pub const NOT_FOUND: Self = Self(404);
    pub const METHOD_NOT_ALLOWED: Self = Self(405);
    pub const CONFLICT: Self = Self(409);
    pub const LENGTH_REQUIRED: Self = Self(411);
    pub const PAYLOAD_TOO_LARGE: Self = Self(413);
    pub const UNSUPPORTED_MEDIA_TYPE: Self = Self(415);
    pub const EXPECTATION_FAILED: Self = Self(417);
    pub const TOO_MANY_REQUESTS: Self = Self(429);
    pub const INTERNAL_SERVER_ERROR: Self = Self(500);
    pub const NOT_IMPLEMENTED: Self = Self(501);
    pub const BAD_GATEWAY: Self = Self(502);
    pub const SERVICE_UNAVAILABLE: Self = Self(503);
    pub const GATEWAY_TIMEOUT: Self = Self(504);
    pub const HTTP_VERSION_NOT_SUPPORTED: Self = Self(505);

    #[must_use]
    pub fn from_u16(value: u16) -> Option<Self> {
        (100..600).contains(&value).then_some(Self(value))
    }

    #[must_use]
    pub fn as_u16(self) -> u16 {
        self.0
    }

    #[must_use]
    pub fn is_error(self) -> bool {
        (400..600).contains(&self.0)
    }

    #[must_use]
    pub fn is_server_error(self) -> bool {
        (500..600).contains(&self.0)
    }

    #[must_use]
    pub fn from_code(code: Code) -> Self {
        match code {
            Code::InvalidArgument | Code::Protocol => Self::BAD_REQUEST,
            Code::Unauthenticated => Self::UNAUTHORIZED,
            Code::PermissionDenied => Self::FORBIDDEN,
            Code::NotFound => Self::NOT_FOUND,
            Code::AlreadyExists => Self::CONFLICT,
            Code::ResourceExhausted => Self::TOO_MANY_REQUESTS,
            Code::UnsupportedFormat => Self::UNSUPPORTED_MEDIA_TYPE,
            Code::Unimplemented => Self::NOT_IMPLEMENTED,
            Code::Unavailable => Self::SERVICE_UNAVAILABLE,
            Code::DeadlineExceeded => Self::GATEWAY_TIMEOUT,
            _ => Self::INTERNAL_SERVER_ERROR,
        }
    }

    #[must_use]
    pub fn code(self) -> Code {
        match self.0 {
            400 => Code::InvalidArgument,
            401 => Code::Unauthenticated,
            403 => Code::PermissionDenied,
            404 => Code::NotFound,
            409 => Code::AlreadyExists,
            413 | 429 => Code::ResourceExhausted,
            415 => Code::UnsupportedFormat,
            501 => Code::Unimplemented,
            502 | 503 => Code::Unavailable,
            504 => Code::DeadlineExceeded,
            500 => Code::Internal,
            value if (400..500).contains(&value) => Code::InvalidArgument,
            _ => Code::Internal,
        }
    }

    #[must_use]
    pub fn reason(self) -> &'static str {
        match self.0 {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            409 => "Conflict",
            411 => "Length Required",
            413 => "Payload Too Large",
            415 => "Unsupported Media Type",
            417 => "Expectation Failed",
            429 => "Too Many Requests",
            500 => "Internal Server Error",
            501 => "Not Implemented",
            502 => "Bad Gateway",
            503 => "Service Unavailable",
            504 => "Gateway Timeout",
            505 => "HTTP Version Not Supported",
            _ => "",
        }
    }

    #[must_use]
    pub fn retry_after_seconds(retry_after_ms: u64) -> u64 {
        retry_after_ms.div_ceil(1000).max(1)
    }
}

impl From<Code> for Status {
    fn from(code: Code) -> Self {
        Self::from_code(code)
    }
}

impl From<Status> for u16 {
    fn from(status: Status) -> Self {
        status.as_u16()
    }
}

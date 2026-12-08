use alloc::string::String;

use apsa_codec::wire::{Reader, Writer};
use apsa_codec::{Decode, Encode};
use bytes::Bytes;
use uuid::Uuid;

use crate::error::into_codec_error;
use crate::{Code, Error, Metadata, MetadataLimits};

pub const MAX_DETAIL_TYPE_BYTES: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Encode)]
pub struct Request {
    pub service: String,
    pub method: String,
    pub method_id: Option<u16>,
    pub request_id: Option<Uuid>,
    pub timeout_ms: Option<u64>,
    pub headers: Metadata,
    pub body: Bytes,
}

impl Request {
    pub fn decode_from(r: &mut Reader<'_>, limits: &MetadataLimits) -> Result<Self, Error> {
        let (mut body, mask) = r.frame()?;
        let service = String::decode(&mut body)?;
        let method = String::decode(&mut body)?;
        let method_id = if mask & 1 != 0 { Some(u16::decode(&mut body)?) } else { None };
        let request_id = if mask & 2 != 0 { Some(Uuid::decode(&mut body)?) } else { None };
        let timeout_ms = if mask & 4 != 0 { Some(u64::decode(&mut body)?) } else { None };
        let headers = Metadata::decode_with(&mut body, limits)?;
        let body = Bytes::decode(&mut body)?;
        Ok(Self { service, method, method_id, request_id, timeout_ms, headers, body })
    }
}

impl Decode<'_> for Request {
    fn decode(r: &mut Reader<'_>) -> Result<Self, apsa_codec::Error> {
        Self::decode_from(r, &MetadataLimits::default()).map_err(into_codec_error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub headers: Metadata,
    pub body: Result<Bytes, WireErrorResponse>,
}

impl Response {
    #[must_use]
    pub fn ok(body: Bytes) -> Self {
        Self { headers: Metadata::new(), body: Ok(body) }
    }

    #[must_use]
    pub fn error(error: WireErrorResponse) -> Self {
        Self { headers: Metadata::new(), body: Err(error) }
    }

    pub fn decode_from(r: &mut Reader<'_>, limits: &MetadataLimits) -> Result<Self, Error> {
        let (mut body, _) = r.frame()?;
        let headers = Metadata::decode_with(&mut body, limits)?;
        let tag = body.byte()?;
        let body = match tag {
            0 => Ok(Bytes::decode(&mut body)?),
            1 => Err(WireErrorResponse::decode_from(&mut body)?),
            other => return Err(Error::InvalidResponseTag(other)),
        };
        Ok(Self { headers, body })
    }
}

impl Encode for Response {
    fn encode(&self, w: &mut Writer) {
        w.frame(0, |w| {
            self.headers.encode(w);
            match &self.body {
                Ok(body) => {
                    w.byte(0);
                    body.encode(w);
                }
                Err(error) => {
                    w.byte(1);
                    error.encode(w);
                }
            }
        });
    }
}

impl Decode<'_> for Response {
    fn decode(r: &mut Reader<'_>) -> Result<Self, apsa_codec::Error> {
        Self::decode_from(r, &MetadataLimits::default()).map_err(into_codec_error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Encode)]
pub struct WireErrorResponse {
    pub code: Code,
    pub message: String,
    pub retry_after_ms: Option<u64>,
    pub detail_type: Option<String>,
    pub detail_payload: Option<Bytes>,
}

impl WireErrorResponse {
    #[must_use]
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), retry_after_ms: None, detail_type: None, detail_payload: None }
    }

    pub fn decode_from(r: &mut Reader<'_>) -> Result<Self, Error> {
        let (mut body, mask) = r.frame()?;
        let code = Code::decode(&mut body)?;
        let message = String::decode(&mut body)?;
        let retry_after_ms = if mask & 1 != 0 { Some(u64::decode(&mut body)?) } else { None };
        let detail_type = if mask & 2 != 0 {
            let detail_type = String::decode(&mut body)?;
            if detail_type.len() > MAX_DETAIL_TYPE_BYTES {
                return Err(Error::DetailTypeTooLong { len_bytes: detail_type.len(), max_bytes: MAX_DETAIL_TYPE_BYTES });
            }
            Some(detail_type)
        } else {
            None
        };
        let detail_payload = if mask & 4 != 0 { Some(Bytes::decode(&mut body)?) } else { None };
        Ok(Self { code, message, retry_after_ms, detail_type, detail_payload })
    }
}

impl Decode<'_> for WireErrorResponse {
    fn decode(r: &mut Reader<'_>) -> Result<Self, apsa_codec::Error> {
        Self::decode_from(r).map_err(into_codec_error)
    }
}

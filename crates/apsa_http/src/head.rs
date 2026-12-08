use apsa_wire::{HeaderName, HeaderValue, Metadata, MetadataLimits};
use uuid::Uuid;

use crate::error::HttpError;
use crate::media;
use crate::metadata;
use crate::status::Status;

const MAX_HEADERS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeadLimits {
    pub(crate) max_head_bytes: usize,
    pub(crate) metadata: MetadataLimits,
}

pub(crate) enum Scanned<T> {
    Complete { value: T, consumed: usize },
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequestHead {
    target: String,
    content_length: usize,
    close: bool,
    headers: Metadata,
}

impl RequestHead {
    pub(crate) fn target(&self) -> &str {
        &self.target
    }

    pub(crate) fn content_length(&self) -> usize {
        self.content_length
    }

    pub(crate) fn is_keep_alive(&self) -> bool {
        !self.close
    }

    pub(crate) fn headers(&self) -> &Metadata {
        &self.headers
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResponseHead {
    status: Status,
    content_length: usize,
    retry_after_ms: Option<u64>,
    request_id: Option<Uuid>,
    close: bool,
    headers: Metadata,
}

impl ResponseHead {
    pub(crate) fn new(status: Status, content_length: usize, retry_after_ms: Option<u64>, request_id: Uuid, headers: Metadata) -> Self {
        Self { status, content_length, retry_after_ms, request_id: Some(request_id), close: false, headers }
    }

    pub(crate) fn status(&self) -> Status {
        self.status
    }

    pub(crate) fn content_length(&self) -> usize {
        self.content_length
    }

    pub(crate) fn is_keep_alive(&self) -> bool {
        !self.close
    }

    pub(crate) fn headers(&self) -> &Metadata {
        &self.headers
    }

    pub(crate) fn is_apsa_media_type(&self) -> bool {
        metadata::find(&self.headers, metadata::CONTENT_TYPE).is_some_and(|value| media::is_media_type(value.as_str()))
    }

    pub(crate) fn close(&mut self) {
        self.close = true;
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(format!("HTTP/1.1 {} {}\r\n", self.status.as_u16(), self.status.reason()).as_bytes());
        write_header(&mut buf, metadata::CONTENT_TYPE, media::MEDIA_TYPE);
        write_header(&mut buf, metadata::CONTENT_LENGTH, &self.content_length.to_string());
        write_header(&mut buf, media::VERSION, &media::version_value());
        if self.status == Status::METHOD_NOT_ALLOWED {
            write_header(&mut buf, metadata::ALLOW, "POST");
        }
        if let Some(retry_after_ms) = self.retry_after_ms {
            write_header(&mut buf, metadata::RETRY_AFTER, &Status::retry_after_seconds(retry_after_ms).to_string());
        }
        if let Some(request_id) = self.request_id {
            write_header(&mut buf, metadata::REQUEST_ID, &request_id.to_string());
        }
        for (name, value) in self.headers.iter() {
            write_header(&mut buf, name.as_str(), value.as_str());
        }
        if self.close {
            write_header(&mut buf, metadata::CONNECTION, "close");
        }
        buf.extend_from_slice(b"\r\n");
        buf
    }
}

pub(crate) fn encode_request(target: &str, request_id: Uuid, content_length: usize) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(format!("POST {target} HTTP/1.1\r\n").as_bytes());
    write_header(&mut buf, metadata::HOST, "apsa");
    write_header(&mut buf, metadata::CONTENT_TYPE, media::MEDIA_TYPE);
    write_header(&mut buf, metadata::ACCEPT, media::MEDIA_TYPE);
    write_header(&mut buf, media::VERSION, &media::version_value());
    write_header(&mut buf, metadata::REQUEST_ID, &request_id.to_string());
    write_header(&mut buf, metadata::CONTENT_LENGTH, &content_length.to_string());
    buf.extend_from_slice(b"\r\n");
    buf
}

fn write_header(buf: &mut Vec<u8>, name: &str, value: &str) {
    buf.extend_from_slice(name.as_bytes());
    buf.extend_from_slice(b": ");
    buf.extend_from_slice(value.as_bytes());
    buf.extend_from_slice(b"\r\n");
}

pub(crate) fn parse_request(raw: &[u8], limits: &HeadLimits) -> Result<Scanned<RequestHead>, HttpError> {
    let mut slots = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut slots);
    let consumed = match request.parse(raw) {
        Ok(httparse::Status::Complete(consumed)) => consumed,
        Ok(httparse::Status::Partial) => return Ok(Scanned::Incomplete),
        Err(_) => return Err(HttpError::MalformedHead),
    };
    if request.version != Some(1) {
        return Err(HttpError::UnsupportedVersion);
    }
    let method = request.method.ok_or(HttpError::MalformedHead)?;
    if method != "POST" {
        return Err(HttpError::MethodNotAllowed { method: method.to_owned() });
    }
    let target = request.path.ok_or(HttpError::MalformedHead)?.to_owned();
    let headers = collect(request.headers, limits.metadata)?;

    if metadata::find(&headers, metadata::TRANSFER_ENCODING).is_some() {
        return Err(HttpError::MissingLength);
    }
    if metadata::find(&headers, metadata::EXPECT).is_some() {
        return Err(HttpError::UnexpectedExpect);
    }
    if metadata::find(&headers, metadata::HOST).is_none_or(|host| host.as_str().is_empty()) {
        return Err(HttpError::MissingHost);
    }
    let content_type = metadata::find(&headers, metadata::CONTENT_TYPE);
    if content_type.is_none_or(|value| !media::is_media_type(value.as_str())) {
        return Err(HttpError::UnsupportedMediaType {
            media_type: content_type.map_or_else(|| "missing".to_owned(), |value| value.as_str().to_owned()),
        });
    }
    let accept = metadata::find(&headers, metadata::ACCEPT);
    if accept.is_none_or(|value| !media::accepts(value.as_str())) {
        return Err(HttpError::UnsupportedMediaType {
            media_type: accept.map_or_else(|| "missing".to_owned(), |value| value.as_str().to_owned()),
        });
    }
    if let Some(version) = metadata::find(&headers, media::VERSION)
        && !media::is_supported_version(version.as_str())
    {
        return Err(HttpError::ProtocolMismatch { version: version.as_str().to_owned() });
    }
    let content_length = parse_length(&headers)?;
    let close = metadata::has_token(&headers, metadata::CONNECTION, "close");
    Ok(Scanned::Complete { value: RequestHead { target, content_length, close, headers }, consumed })
}

pub(crate) fn parse_response(raw: &[u8], limits: &HeadLimits) -> Result<Scanned<ResponseHead>, HttpError> {
    let mut slots = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut response = httparse::Response::new(&mut slots);
    let consumed = match response.parse(raw) {
        Ok(httparse::Status::Complete(consumed)) => consumed,
        Ok(httparse::Status::Partial) => return Ok(Scanned::Incomplete),
        Err(_) => return Err(HttpError::MalformedHead),
    };
    if response.version != Some(1) {
        return Err(HttpError::UnsupportedVersion);
    }
    let status = Status::from_u16(response.code.ok_or(HttpError::MalformedHead)?).ok_or(HttpError::MalformedHead)?;
    let headers = collect(response.headers, limits.metadata)?;
    let content_length = parse_length(&headers)?;
    let request_id = metadata::find(&headers, metadata::REQUEST_ID)
        .map(|value| Uuid::parse_str(value.as_str()).map_err(|_| HttpError::InvalidRequestId))
        .transpose()?;
    let retry_after_ms = metadata::find(&headers, metadata::RETRY_AFTER)
        .map(|value| value.as_str().parse::<u64>().map(|seconds| seconds.saturating_mul(1000)).map_err(|_| HttpError::MalformedHead))
        .transpose()?;
    let close = metadata::has_token(&headers, metadata::CONNECTION, "close");
    Ok(Scanned::Complete { value: ResponseHead { status, content_length, retry_after_ms, request_id, close, headers }, consumed })
}

fn collect(raw: &[httparse::Header<'_>], limits: MetadataLimits) -> Result<Metadata, HttpError> {
    if raw.len() > limits.max_headers_count {
        return Err(HttpError::TooManyHeaders { count: raw.len(), max_headers_count: limits.max_headers_count });
    }
    let mut headers = Metadata::new();
    let mut bytes = 0usize;
    let mut lengths = 0usize;
    for header in raw {
        let name = header.name.to_ascii_lowercase();
        let name = HeaderName::parse(&name).map_err(|_| HttpError::InvalidMetadata)?;
        let value = std::str::from_utf8(header.value).map_err(|_| HttpError::InvalidMetadata)?;
        let value = HeaderValue::parse(value).map_err(|_| HttpError::InvalidMetadata)?;
        if name.as_str() == metadata::CONTENT_LENGTH {
            lengths += 1;
            if lengths > 1 {
                return Err(HttpError::InvalidLength);
            }
        }
        bytes += name.as_str().len() + value.as_str().len();
        if bytes > limits.max_headers_bytes {
            return Err(HttpError::HeadersTooLarge { bytes, max_headers_bytes: limits.max_headers_bytes });
        }
        headers.insert(name, value);
    }
    Ok(headers)
}

fn parse_length(headers: &Metadata) -> Result<usize, HttpError> {
    let raw = metadata::find(headers, metadata::CONTENT_LENGTH).ok_or(HttpError::MissingLength)?.as_str();
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(HttpError::InvalidLength);
    }
    raw.parse::<usize>().map_err(|_| HttpError::InvalidLength)
}

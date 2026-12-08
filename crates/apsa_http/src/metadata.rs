use apsa_wire::{HeaderName, HeaderValue, Metadata};
use uuid::Uuid;

use crate::error::HttpError;

pub(crate) const PREFIX: &str = "x-apsa-";

pub(crate) const ACCEPT: &str = "accept";
pub(crate) const ALLOW: &str = "allow";
pub(crate) const AUTHORIZATION: &str = "authorization";
pub(crate) const CONNECTION: &str = "connection";
pub(crate) const CONTENT_LENGTH: &str = "content-length";
pub(crate) const CONTENT_TYPE: &str = "content-type";
pub(crate) const EXPECT: &str = "expect";
pub(crate) const HOST: &str = "host";
pub(crate) const REQUEST_ID: &str = "x-request-id";
pub(crate) const RETRY_AFTER: &str = "retry-after";
pub(crate) const TRANSFER_ENCODING: &str = "transfer-encoding";

pub(crate) fn find<'a>(headers: &'a Metadata, name: &str) -> Option<&'a HeaderValue> {
    headers.iter().find(|(header, _)| header.as_str() == name).map(|(_, value)| value)
}

pub(crate) fn has_token(headers: &Metadata, name: &str, token: &str) -> bool {
    find(headers, name).is_some_and(|value| value.as_str().split(',').any(|item| item.trim().eq_ignore_ascii_case(token)))
}

pub(crate) fn project_request_headers(headers: &Metadata) -> Result<(Option<Uuid>, Metadata), HttpError> {
    let mut request_id = None;
    let mut projected = Metadata::new();
    for (name, value) in headers.iter() {
        let raw = name.as_str();
        if raw == REQUEST_ID {
            request_id = Some(Uuid::parse_str(value.as_str()).map_err(|_| HttpError::InvalidRequestId)?);
        } else if raw == AUTHORIZATION {
            projected.insert(name.clone(), value.clone());
        } else if let Some(key) = raw.strip_prefix(PREFIX) {
            if key == "version" {
                continue;
            }
            let name = HeaderName::parse(key).map_err(|_| HttpError::InvalidMetadata)?;
            projected.insert(name, value.clone());
        }
    }
    Ok((request_id, projected))
}

pub(crate) fn project_response_headers(headers: &Metadata) -> Metadata {
    let mut projected = Metadata::new();
    for (name, value) in headers.iter() {
        if name.as_str() == "version" {
            continue;
        }
        if let Ok(name) = HeaderName::parse(&format!("{PREFIX}{name}")) {
            projected.insert(name, value.clone());
        }
    }
    projected
}

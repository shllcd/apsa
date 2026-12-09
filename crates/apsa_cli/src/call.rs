use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use apsa::{Bytes, Channel, Ctx, Endpoint, HeaderName, HeaderValue, Metadata, Uuid};

use crate::error::{CliError, Result};

pub struct Call {
    pub endpoint: String,
    pub service: String,
    pub method: String,
    pub input: Option<PathBuf>,
    pub timeout_ms: u64,
    pub headers: Vec<String>,
}

pub async fn run(call: Call) -> Result<bool> {
    let endpoint = parse_endpoint(&call.endpoint)?;
    let body = match &call.input {
        Some(path) => Bytes::from(std::fs::read(path)?),
        None => Bytes::new(),
    };
    let request = apsa::wire::Request {
        service: call.service,
        method: call.method,
        method_id: None,
        request_id: Some(Uuid::now_v7()),
        timeout_ms: Some(call.timeout_ms),
        headers: metadata(&call.headers)?,
        body,
    };
    let cx = Ctx::new().with_timeout_ms(call.timeout_ms);
    let channel = Channel::builder(endpoint).timeout_ms(call.timeout_ms).connect().await?;
    match channel.call(&cx, request).await?.body {
        Ok(body) => {
            std::io::stdout().write_all(&body)?;
            Ok(true)
        }
        Err(error) => {
            eprintln!("apsa call: {:?}: {}", error.code, error.message);
            Ok(false)
        }
    }
}

fn metadata(headers: &[String]) -> Result<Metadata> {
    let mut metadata = Metadata::new();
    for raw in headers {
        let (name, value) = raw.split_once('=').ok_or_else(|| CliError::Message(format!("header `{raw}` must be `name=value`")))?;
        metadata.insert(HeaderName::parse(name)?, HeaderValue::parse(value)?);
    }
    Ok(metadata)
}

fn parse_endpoint(raw: &str) -> Result<Endpoint> {
    if let Some(rest) = raw.strip_prefix("tcp://") {
        let addr =
            rest.parse::<SocketAddr>().map_err(|error| CliError::Endpoint { endpoint: raw.to_owned(), reason: error.to_string() })?;
        return Ok(Endpoint::tcp(addr));
    }
    #[cfg(unix)]
    if let Some(rest) = raw.strip_prefix("uds://") {
        return Ok(Endpoint::uds(Path::new(rest)));
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Ok(Endpoint::http(raw)?);
    }
    Err(CliError::Endpoint { endpoint: raw.to_owned(), reason: "use tcp://, uds://, http:// or https://".to_owned() })
}

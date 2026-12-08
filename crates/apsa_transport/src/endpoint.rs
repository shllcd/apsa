use std::fmt;
#[cfg(feature = "tcp")]
use std::net::SocketAddr;
#[cfg(all(feature = "uds", unix))]
use std::path::PathBuf;

#[cfg(feature = "http")]
use crate::ChannelError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    #[cfg(feature = "tcp")]
    Tcp(SocketAddr),
    #[cfg(all(feature = "uds", unix))]
    Uds(PathBuf),
    #[cfg(feature = "http")]
    Http(HttpEndpoint),
    #[cfg(all(feature = "http", feature = "uds", unix))]
    HttpUds(PathBuf),
}

#[cfg(feature = "http")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpEndpoint {
    host: String,
    port: u16,
    authority: String,
    is_tls: bool,
}

impl Endpoint {
    #[cfg(feature = "tcp")]
    #[must_use]
    pub fn tcp(addr: SocketAddr) -> Self {
        Self::Tcp(addr)
    }

    #[cfg(all(feature = "uds", unix))]
    #[must_use]
    pub fn uds(path: impl Into<PathBuf>) -> Self {
        Self::Uds(path.into())
    }

    #[cfg(feature = "http")]
    pub fn http(url: impl Into<String>) -> Result<Self, ChannelError> {
        let url = url.into();
        HttpEndpoint::parse(&url).map(Self::Http)
    }

    #[cfg(all(feature = "http", feature = "uds", unix))]
    #[must_use]
    pub fn http_uds(path: impl Into<PathBuf>) -> Self {
        Self::HttpUds(path.into())
    }
}

#[cfg(feature = "http")]
impl HttpEndpoint {
    fn parse(url: &str) -> Result<Self, ChannelError> {
        let (is_tls, rest, default_port) = if let Some(rest) = url.strip_prefix("https://") {
            (true, rest, 443)
        } else if let Some(rest) = url.strip_prefix("http://") {
            (false, rest, 80)
        } else {
            return Err(invalid(url, "scheme must be http or https"));
        };
        let origin = rest.strip_suffix('/').unwrap_or(rest);
        if origin.is_empty() {
            return Err(invalid(url, "host is missing"));
        }
        if origin.contains('/') || origin.contains('?') || origin.contains('#') {
            return Err(invalid(url, "path, query and fragment are not allowed"));
        }
        if origin.contains('@') {
            return Err(invalid(url, "userinfo is not allowed"));
        }
        let (host, port) = split_authority(url, origin, default_port)?;
        let authority = format!("{host}:{port}");
        Ok(Self { host, port, authority, is_tls })
    }

    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    #[must_use]
    pub fn is_tls(&self) -> bool {
        self.is_tls
    }

    #[must_use]
    pub fn authority(&self) -> &str {
        &self.authority
    }
}

#[cfg(feature = "http")]
fn split_authority(url: &str, origin: &str, default_port: u16) -> Result<(String, u16), ChannelError> {
    if let Some(rest) = origin.strip_prefix('[') {
        let Some((host, tail)) = rest.split_once(']') else {
            return Err(invalid(url, "IPv6 host is not closed"));
        };
        let port = match tail.strip_prefix(':') {
            Some(port) => parse_port(url, port)?,
            None if tail.is_empty() => default_port,
            None => return Err(invalid(url, "invalid authority")),
        };
        if host.is_empty() {
            return Err(invalid(url, "host is missing"));
        }
        return Ok((host.to_owned(), port));
    }
    let (host, port) = match origin.split_once(':') {
        Some((host, port)) => (host, parse_port(url, port)?),
        None => (origin, default_port),
    };
    if host.is_empty() {
        return Err(invalid(url, "host is missing"));
    }
    if host.contains(':') {
        return Err(invalid(url, "IPv6 hosts must be bracketed"));
    }
    Ok((host.to_owned(), port))
}

#[cfg(feature = "http")]
fn parse_port(url: &str, raw: &str) -> Result<u16, ChannelError> {
    match raw.parse::<u16>() {
        Ok(0) | Err(_) => Err(invalid(url, "port must be between 1 and 65535")),
        Ok(port) => Ok(port),
    }
}

#[cfg(feature = "http")]
fn invalid(endpoint: &str, reason: &'static str) -> ChannelError {
    ChannelError::InvalidEndpoint { endpoint: endpoint.to_owned(), reason }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(feature = "tcp")]
            Self::Tcp(addr) => write!(f, "tcp://{addr}"),
            #[cfg(all(feature = "uds", unix))]
            Self::Uds(path) => write!(f, "uds://{}", path.display()),
            #[cfg(feature = "http")]
            Self::Http(endpoint) => {
                let scheme = if endpoint.is_tls { "https" } else { "http" };
                write!(f, "{scheme}://{}", endpoint.authority)
            }
            #[cfg(all(feature = "http", feature = "uds", unix))]
            Self::HttpUds(path) => write!(f, "http+uds://{}", path.display()),
        }
    }
}

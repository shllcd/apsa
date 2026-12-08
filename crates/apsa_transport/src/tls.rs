use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_io::{AsyncRead, AsyncWrite};
use futures_rustls::pki_types::{CertificateDer, ServerName};
use futures_rustls::rustls::crypto::CryptoProvider;
use futures_rustls::rustls::server::WebPkiClientVerifier;
use futures_rustls::rustls::{ClientConfig, RootCertStore, ServerConfig};
use futures_rustls::{TlsAcceptor, TlsConnector};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsServerConfig {
    pub cert_pem: PathBuf,
    pub key_pem: PathBuf,
    pub client_ca_pem: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsClientConfig {
    pub roots: Roots,
    pub server_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Roots {
    Webpki,
    Pem(PathBuf),
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TlsError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: std::io::Error },
    #[error("malformed or missing PEM material")]
    Pem,
    #[error("invalid TLS configuration: {0}")]
    Config(String),
    #[error("TLS handshake failed: {0}")]
    Handshake(String),
}

#[derive(Clone)]
pub(crate) struct ServerTls {
    acceptor: TlsAcceptor,
}

#[derive(Clone)]
pub(crate) struct ClientTls {
    connector: TlsConnector,
    server_name: Option<String>,
}

impl TlsServerConfig {
    pub(crate) fn load(&self) -> Result<ServerTls, TlsError> {
        let certs = read_certs(&self.cert_pem)?;
        let key = read_key(&self.key_pem)?;
        let provider = provider();
        let builder = ServerConfig::builder_with_provider(Arc::clone(&provider)).with_safe_default_protocol_versions().map_err(config)?;
        let config = match &self.client_ca_pem {
            Some(path) => {
                let mut roots = RootCertStore::empty();
                for cert in read_certs(path)? {
                    roots.add(cert).map_err(config)?;
                }
                let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider).build().map_err(config)?;
                builder.with_client_cert_verifier(verifier).with_single_cert(certs, key).map_err(config)?
            }
            None => builder.with_no_client_auth().with_single_cert(certs, key).map_err(config)?,
        };
        Ok(ServerTls { acceptor: TlsAcceptor::from(Arc::new(config)) })
    }
}

impl TlsClientConfig {
    pub(crate) fn load(&self) -> Result<ClientTls, TlsError> {
        let mut roots = RootCertStore::empty();
        match &self.roots {
            Roots::Webpki => roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
            Roots::Pem(path) => {
                for cert in read_certs(path)? {
                    roots.add(cert).map_err(config)?;
                }
            }
        }
        let config = ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .map_err(config)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(ClientTls { connector: TlsConnector::from(Arc::new(config)), server_name: self.server_name.clone() })
    }
}

impl ClientTls {
    pub(crate) fn server_name(&self, host: &str) -> Result<ServerName<'static>, TlsError> {
        self.server_name
            .clone()
            .unwrap_or_else(|| host.to_owned())
            .try_into()
            .map_err(|_| TlsError::Config(format!("invalid server name {host}")))
    }

    pub(crate) async fn connect<S>(&self, name: ServerName<'static>, stream: S) -> Result<futures_rustls::client::TlsStream<S>, TlsError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        self.connector.connect(name, stream).await.map_err(|error| TlsError::Handshake(error.to_string()))
    }
}

impl ServerTls {
    pub(crate) async fn accept<S>(&self, stream: S) -> Result<futures_rustls::server::TlsStream<S>, TlsError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        self.acceptor.accept(stream).await.map_err(|error| TlsError::Handshake(error.to_string()))
    }
}

fn read_certs(path: &Path) -> Result<Vec<CertificateDer<'static>>, TlsError> {
    let file = File::open(path).map_err(|source| TlsError::Read { path: path.to_owned(), source })?;
    rustls_pemfile::certs(&mut BufReader::new(file))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| TlsError::Pem)
        .and_then(|certs| if certs.is_empty() { Err(TlsError::Pem) } else { Ok(certs) })
}

fn read_key(path: &Path) -> Result<futures_rustls::pki_types::PrivateKeyDer<'static>, TlsError> {
    let file = File::open(path).map_err(|source| TlsError::Read { path: path.to_owned(), source })?;
    rustls_pemfile::private_key(&mut BufReader::new(file)).map_err(|_| TlsError::Pem)?.ok_or(TlsError::Pem)
}

#[expect(deprecated, reason = "the ring provider is the configured crypto backend; the post-quantum default is not used")]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(futures_rustls::rustls::crypto::ring::default_provider())
}

fn config(error: impl std::fmt::Display) -> TlsError {
    TlsError::Config(error.to_string())
}

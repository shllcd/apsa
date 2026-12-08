use std::sync::Arc;

use apsa_core::{DynService, Layer};

use crate::channel::{Channel, Inner, NetworkChannel, open_stream};
use crate::endpoint::Endpoint;
use crate::error::ChannelError;
#[cfg(feature = "http")]
use crate::limits::Limits;
use crate::pool::Pool;
use crate::retry::RetryPolicy;
#[cfg(feature = "tls")]
use crate::tls::TlsClientConfig;

type LayerFn = Arc<dyn Fn(DynService) -> DynService + Send + Sync>;

#[derive(Clone)]
pub struct ChannelBuilder {
    endpoint: Endpoint,
    timeout_ms: u64,
    pool_size: usize,
    keep_alive_ms: u64,
    retry: RetryPolicy,
    layers: Vec<LayerFn>,
    #[cfg(feature = "tls")]
    tls: Option<TlsClientConfig>,
}

impl ChannelBuilder {
    pub(crate) fn new(endpoint: Endpoint) -> Self {
        Self {
            endpoint,
            timeout_ms: 10_000,
            pool_size: 8,
            keep_alive_ms: 30_000,
            retry: RetryPolicy::none(),
            layers: Vec::new(),
            #[cfg(feature = "tls")]
            tls: None,
        }
    }

    #[must_use]
    pub fn timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    #[must_use]
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.pool_size = pool_size;
        self
    }

    #[must_use]
    pub fn keep_alive_ms(mut self, keep_alive_ms: u64) -> Self {
        self.keep_alive_ms = keep_alive_ms;
        self
    }

    #[must_use]
    pub fn retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    #[cfg(feature = "tls")]
    #[must_use]
    pub fn tls(mut self, tls: TlsClientConfig) -> Self {
        self.tls = Some(tls);
        self
    }

    #[must_use]
    pub fn layer<L>(mut self, layer: L) -> Self
    where
        L: Layer<DynService> + Clone + Send + Sync + 'static,
    {
        self.layers.push(Arc::new(move |inner| DynService::new(layer.clone().layer(inner))));
        self
    }

    pub async fn connect(&self) -> Result<Channel, ChannelError> {
        #[cfg(feature = "tls")]
        let tls = match &self.tls {
            Some(config) => Some(config.load()?),
            None => None,
        };
        #[cfg(not(feature = "tls"))]
        let tls: Option<crate::channel::ClientTls> = None;
        self.check_tls(tls.is_some())?;
        let pool = Pool::new(self.pool_size, self.keep_alive_ms);
        pool.insert(open_stream(&self.endpoint, tls.as_ref(), self.timeout_ms).await?);
        let inner = match &self.endpoint {
            #[cfg(feature = "tcp")]
            Endpoint::Tcp(_) => Inner::Network(NetworkChannel::new(self.endpoint.clone(), self.timeout_ms, self.retry, pool, tls)),
            #[cfg(all(feature = "uds", unix))]
            Endpoint::Uds(_) => Inner::Network(NetworkChannel::new(self.endpoint.clone(), self.timeout_ms, self.retry, pool, tls)),
            #[cfg(feature = "http")]
            Endpoint::Http(_) => Inner::Http(crate::channel::HttpChannel::new(
                self.endpoint.clone(),
                self.timeout_ms,
                self.retry,
                Limits::default().into(),
                pool,
                tls,
            )),
            #[cfg(all(feature = "http", feature = "uds", unix))]
            Endpoint::HttpUds(_) => Inner::Http(crate::channel::HttpChannel::new(
                self.endpoint.clone(),
                self.timeout_ms,
                self.retry,
                Limits::default().into(),
                pool,
                tls,
            )),
        };
        let channel = Channel::from_inner(inner);
        if self.layers.is_empty() {
            return Ok(channel);
        }
        let mut service = DynService::new(channel);
        for layer in &self.layers {
            service = layer(service);
        }
        Ok(Channel::from_inner(Inner::Layered(service)))
    }

    fn check_tls(&self, has_tls: bool) -> Result<(), ChannelError> {
        #[cfg(not(feature = "tls"))]
        let _ = has_tls;
        match &self.endpoint {
            #[cfg(feature = "http")]
            Endpoint::Http(endpoint) if endpoint.is_tls() != has_tls => Err(ChannelError::TlsMisuse),
            #[cfg(all(feature = "http", feature = "uds", unix))]
            Endpoint::HttpUds(_) if has_tls => Err(ChannelError::TlsMisuse),
            _ => Ok(()),
        }
    }
}

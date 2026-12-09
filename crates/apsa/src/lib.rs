pub mod channel;
pub mod context;
pub mod error;
#[cfg(feature = "http")]
pub mod http;
pub mod layer;
pub mod server;
pub mod service;

pub use apsa_codec as codec;
#[cfg(feature = "db")]
pub use apsa_db as db;
pub use apsa_wire as wire;
pub use bytes::Bytes;
pub use uuid::Uuid;

pub type Timestamp = u64;

pub use crate::channel::{Channel, ChannelBuilder, Endpoint, RetryPolicy};
pub use crate::context::{Ctx, HeaderName, HeaderValue, Metadata};
pub use crate::error::{BoxError, CallError, ChannelError, Code, DetailError, RpcError, ServerError, WireError};
#[cfg(feature = "http")]
pub use crate::http::{HttpConfig, HttpError, HttpGateway, HttpLimits, HttpListener, HttpResponse, Status};
pub use crate::server::{Limits, Server, Shutdown, TaskFailure, Tasks, TasksReport, Wake};
#[cfg(feature = "tls")]
pub use crate::server::{Roots, TlsClientConfig, TlsError, TlsServerConfig};
pub use crate::service::{DynService, Layer, Routable, Router, Service};

#[macro_export]
macro_rules! include_schema {
    ($name:literal) => {
        include!(concat!(env!("OUT_DIR"), "/apsa/", $name, ".rs"));
    };
}

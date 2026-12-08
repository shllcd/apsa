use apsa_wire::MetadataLimits;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_message_bytes: usize,
    pub metadata: MetadataLimits,
    pub max_concurrent_requests_per_conn: usize,
    pub idle_timeout_ms: u64,
    pub shutdown_grace_ms: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_message_bytes: 4 * 1024 * 1024,
            metadata: MetadataLimits::default(),
            max_concurrent_requests_per_conn: 16,
            idle_timeout_ms: 60_000,
            shutdown_grace_ms: 10_000,
        }
    }
}

#[cfg(feature = "http")]
impl From<Limits> for apsa_http::HttpLimits {
    fn from(limits: Limits) -> Self {
        let defaults = Self::default();
        Self {
            max_message_bytes: limits.max_message_bytes,
            max_head_bytes: defaults.max_head_bytes,
            metadata: limits.metadata,
            idle_timeout_ms: limits.idle_timeout_ms,
        }
    }
}

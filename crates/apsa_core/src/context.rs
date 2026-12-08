use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use apsa_wire::{HeaderName, HeaderValue, Metadata, Request};
use uuid::Uuid;

#[derive(Clone)]
pub struct Ctx {
    inner: Arc<Inner>,
}

#[derive(Clone)]
struct Inner {
    request_id: Uuid,
    deadline: Option<Instant>,
    service: String,
    method: String,
    idempotent: bool,
    metadata: Arc<Metadata>,
    extensions: Arc<Extensions>,
}

#[derive(Clone, Default)]
struct Extensions {
    values: HashMap<TypeId, Arc<dyn Any + Send + Sync>>,
}

impl Ctx {
    #[must_use]
    pub fn from_request(request: &Request) -> Self {
        let cx = match request.request_id {
            Some(request_id) => Self::new().with_request_id(request_id),
            None => Self::new(),
        };
        let cx = match request.timeout_ms {
            Some(timeout_ms) => cx.with_timeout_ms(timeout_ms),
            None => cx,
        };
        cx.with_metadata(request.headers.clone())
    }

    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                request_id: Uuid::now_v7(),
                deadline: None,
                service: String::new(),
                method: String::new(),
                idempotent: false,
                metadata: Arc::new(Metadata::new()),
                extensions: Arc::new(Extensions::default()),
            }),
        }
    }

    #[must_use]
    pub fn with_request_id(&self, request_id: Uuid) -> Self {
        self.edit(|inner| inner.request_id = request_id)
    }

    #[must_use]
    pub fn with_timeout_ms(&self, timeout_ms: u64) -> Self {
        let deadline = Instant::now().checked_add(Duration::from_millis(timeout_ms));
        self.edit(|inner| inner.deadline = deadline)
    }

    #[must_use]
    pub fn with_service(&self, service: &str) -> Self {
        self.edit(|inner| inner.service = service.to_owned())
    }

    #[must_use]
    pub fn with_method(&self, method: &str) -> Self {
        self.edit(|inner| inner.method = method.to_owned())
    }

    #[must_use]
    pub fn with_idempotent(&self, is_idempotent: bool) -> Self {
        self.edit(|inner| inner.idempotent = is_idempotent)
    }

    #[must_use]
    pub fn with_metadata(&self, metadata: Metadata) -> Self {
        self.edit(|inner| inner.metadata = Arc::new(metadata))
    }

    #[must_use]
    pub fn with_header(&self, name: HeaderName, value: HeaderValue) -> Self {
        self.edit(|inner| {
            let mut metadata = (*inner.metadata).clone();
            metadata.insert(name, value);
            inner.metadata = Arc::new(metadata);
        })
    }

    #[must_use]
    pub fn with_ext<T: Send + Sync + 'static>(&self, value: T) -> Self {
        self.edit(|inner| {
            let mut extensions = (*inner.extensions).clone();
            extensions.values.insert(TypeId::of::<T>(), Arc::new(value));
            inner.extensions = Arc::new(extensions);
        })
    }

    #[must_use]
    pub fn request_id(&self) -> Uuid {
        self.inner.request_id
    }

    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.inner.deadline
    }

    #[must_use]
    pub fn remaining_ms(&self) -> Option<u64> {
        let remaining = self.inner.deadline?.saturating_duration_since(Instant::now());
        Some(u64::try_from(remaining.as_millis()).unwrap_or(u64::MAX))
    }

    #[must_use]
    pub fn service(&self) -> &str {
        &self.inner.service
    }

    #[must_use]
    pub fn method(&self) -> &str {
        &self.inner.method
    }

    #[must_use]
    pub fn is_idempotent(&self) -> bool {
        self.inner.idempotent
    }

    #[must_use]
    pub fn header(&self, name: &HeaderName) -> Option<&HeaderValue> {
        self.inner.metadata.get(name)
    }

    pub fn metadata(&self) -> impl Iterator<Item = (&HeaderName, &HeaderValue)> {
        self.inner.metadata.iter()
    }

    #[must_use]
    pub fn ext<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.inner.extensions.values.get(&TypeId::of::<T>())?.downcast_ref::<T>()
    }

    #[must_use]
    pub fn child(&self) -> Self {
        self.edit(|inner| {
            inner.request_id = Uuid::now_v7();
            inner.service = String::new();
            inner.method = String::new();
            inner.idempotent = false;
        })
    }

    fn edit(&self, edit: impl FnOnce(&mut Inner)) -> Self {
        let mut inner = (*self.inner).clone();
        edit(&mut inner);
        Self { inner: Arc::new(inner) }
    }
}

impl Default for Ctx {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Ctx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ctx")
            .field("request_id", &self.inner.request_id)
            .field("deadline", &self.inner.deadline)
            .field("service", &self.inner.service)
            .field("method", &self.inner.method)
            .field("idempotent", &self.inner.idempotent)
            .field("metadata", &self.inner.metadata.len())
            .field("extensions", &self.inner.extensions.values.len())
            .finish()
    }
}

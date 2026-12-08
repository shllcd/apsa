use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use event_listener::Event;

use super::signal::SignalGuard;

#[derive(Clone, Debug)]
pub struct Shutdown {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    shared: Arc<Shared>,
    _signal_watch: Option<SignalGuard>,
}

#[derive(Debug)]
pub(crate) struct Shared {
    triggered: AtomicBool,
    event: Event,
}

impl Shutdown {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                shared: Arc::new(Shared { triggered: AtomicBool::new(false), event: Event::new() }),
                _signal_watch: None,
            }),
        }
    }

    pub fn on_signal() -> std::io::Result<Self> {
        let shared = Arc::new(Shared { triggered: AtomicBool::new(false), event: Event::new() });
        let signal_watch = SignalGuard::watch(Arc::clone(&shared))?;
        Ok(Self { inner: Arc::new(Inner { shared, _signal_watch: Some(signal_watch) }) })
    }

    pub fn trigger(&self) {
        self.inner.shared.trigger();
    }

    #[must_use]
    pub fn is_triggered(&self) -> bool {
        self.inner.shared.is_triggered()
    }

    pub async fn wait(&self) {
        self.inner.shared.wait().await;
    }
}

impl Default for Shutdown {
    fn default() -> Self {
        Self::new()
    }
}

impl Shared {
    pub(crate) fn trigger(&self) {
        if !self.triggered.swap(true, Ordering::SeqCst) {
            self.event.notify(usize::MAX);
        }
    }

    pub(crate) fn is_triggered(&self) -> bool {
        self.triggered.load(Ordering::SeqCst)
    }

    async fn wait(&self) {
        if self.is_triggered() {
            return;
        }
        let listener = self.event.listen();
        if self.is_triggered() {
            return;
        }
        listener.await;
    }
}

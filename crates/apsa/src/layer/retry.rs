use std::time::Duration;

use apsa_core::{Ctx, Layer, RpcError, Service};
use apsa_transport::RetryPolicy;
use apsa_wire::{Request, Response};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    policy: RetryPolicy,
}

impl Retry {
    #[must_use]
    pub const fn new(policy: RetryPolicy) -> Self {
        Self { policy }
    }

    #[must_use]
    pub const fn policy(&self) -> RetryPolicy {
        self.policy
    }
}

impl<S: Service> Layer<S> for Retry {
    type Output = RetryService<S>;

    fn layer(self, inner: S) -> Self::Output {
        RetryService { inner, policy: self.policy }
    }
}

pub struct RetryService<S> {
    inner: S,
    policy: RetryPolicy,
}

impl<S: Service> Service for RetryService<S> {
    async fn call(&self, cx: &Ctx, req: Request) -> Result<Response, RpcError> {
        let mut attempt = 1;
        loop {
            match self.inner.call(cx, req.clone()).await {
                Ok(response) => return Ok(response),
                Err(error) => {
                    let Some(delay_ms) = self.policy.retry_delay_ms(attempt, cx, &error) else {
                        return Err(error);
                    };
                    async_io::Timer::after(Duration::from_millis(delay_ms)).await;
                    attempt = attempt.saturating_add(1);
                }
            }
        }
    }
}

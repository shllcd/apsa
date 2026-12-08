use apsa_core::{Code, Ctx, RpcError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    max_attempts: u32,
    backoff: Backoff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backoff {
    None,
    Fixed { delay_ms: u64 },
    Exponential { base_ms: u64, max_ms: u64 },
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self::none()
    }
}

impl RetryPolicy {
    #[must_use]
    pub const fn none() -> Self {
        Self { max_attempts: 1, backoff: Backoff::None }
    }

    #[must_use]
    pub const fn fixed(max_attempts: u32, delay_ms: u64) -> Self {
        Self { max_attempts, backoff: Backoff::Fixed { delay_ms } }
    }

    #[must_use]
    pub const fn exponential(max_attempts: u32, base_ms: u64, max_ms: u64) -> Self {
        Self { max_attempts, backoff: Backoff::Exponential { base_ms, max_ms } }
    }

    #[must_use]
    pub fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    #[must_use]
    pub fn backoff_ms(&self, attempt: u32) -> u64 {
        match self.backoff {
            Backoff::None => 0,
            Backoff::Fixed { delay_ms } => delay_ms,
            Backoff::Exponential { base_ms, max_ms } => {
                let shift = attempt.saturating_sub(1).min(32);
                base_ms.saturating_mul(1u64.checked_shl(shift).unwrap_or(u64::MAX)).min(max_ms)
            }
        }
    }

    #[must_use]
    pub fn retry_delay_ms(&self, attempt: u32, cx: &Ctx, error: &RpcError) -> Option<u64> {
        if attempt >= self.max_attempts || !cx.is_idempotent() || !is_retryable(error.code()) {
            return None;
        }
        let delay_ms = self.backoff_ms(attempt).max(error.retry_after_ms().unwrap_or(0));
        if let Some(remaining_ms) = cx.remaining_ms()
            && remaining_ms < delay_ms
        {
            return None;
        }
        Some(delay_ms)
    }
}

fn is_retryable(code: Code) -> bool {
    matches!(code, Code::Unavailable | Code::DeadlineExceeded | Code::ResourceExhausted)
}

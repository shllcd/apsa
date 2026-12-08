use std::future::Future;

use apsa_wire::Response;

use crate::context::Ctx;
use crate::error::{Code, RpcError};
use crate::lifecycle::time::{self, Completion};

pub async fn within(cx: &Ctx, call: impl Future<Output = Result<Response, RpcError>>) -> Result<Response, RpcError> {
    let call = std::pin::pin!(call);
    match cx.remaining_ms() {
        None => call.await,
        Some(0) => Err(exceeded()),
        Some(remaining_ms) => match time::within_ms(remaining_ms, call).await {
            Completion::Finished(result) => result,
            Completion::TimedOut => Err(exceeded()),
        },
    }
}

fn exceeded() -> RpcError {
    RpcError::new(Code::DeadlineExceeded, "deadline exceeded")
}

use std::future::Future;
use std::time::Duration;

use async_io::Timer;
use futures_lite::future;

pub(crate) enum Completion<T> {
    Finished(T),
    TimedOut,
}

pub(crate) async fn within_ms<T>(timeout_ms: u64, future: impl Future<Output = T>) -> Completion<T> {
    future::or(async { Completion::Finished(future.await) }, async {
        Timer::after(Duration::from_millis(timeout_ms)).await;
        Completion::TimedOut
    })
    .await
}

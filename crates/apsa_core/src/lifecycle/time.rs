use std::future::Future;
use std::time::Duration;

use futures_lite::future::or;

pub(crate) enum Completion<T> {
    Finished(T),
    TimedOut,
}

pub(crate) async fn sleep_ms(delay_ms: u64) {
    async_io::Timer::after(Duration::from_millis(delay_ms)).await;
}

pub(crate) async fn within_ms<T>(timeout_ms: u64, future: impl Future<Output = T>) -> Completion<T> {
    let work = async move { Completion::Finished(future.await) };
    let timeout = async move {
        sleep_ms(timeout_ms).await;
        Completion::TimedOut
    };
    or(work, timeout).await
}

mod support;

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use apsa_core::{BoxError, Ctx, Router, RpcError, Service, Shutdown, Tasks};
use async_executor::Executor;
use async_io::Timer;
use futures_lite::future::block_on;

use support::{Echo, Tag, body, request};

#[test]
fn echo_router_and_periodic_work_shut_down_cleanly() -> Result<(), Box<dyn Error>> {
    let executor = Arc::new(Executor::new());
    let shutdown = Shutdown::new();
    let tasks = Tasks::new(Arc::clone(&executor), shutdown.clone());
    let router = Router::new().mount(Echo).layer(Tag("traced"));

    let ticks = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&ticks);
    let _wake = tasks.every_ms("chores", 10, move || {
        let counter = Arc::clone(&counter);
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok::<(), BoxError>(())
        }
    });

    let report = block_on(executor.run(async {
        Timer::after(Duration::from_millis(40)).await;
        let response = router.call(&Ctx::new(), request("echo", "say")).await?;
        assert_eq!(body(response), "0traced");
        assert!(ticks.load(Ordering::SeqCst) >= 2);
        shutdown.trigger();
        Ok::<_, RpcError>(tasks.join_with_grace_ms(1_000).await)
    }))?;

    assert!(report.failures().is_empty());
    assert_eq!(report.timed_out(), 0);
    Ok(())
}

use std::thread;
use std::time::Duration;

use apsa_core::Shutdown;
use async_io::Timer;
use futures_lite::future::{block_on, or, poll_once};

fn wait_within(shutdown: &Shutdown, timeout_ms: u64) -> bool {
    let wait = async {
        shutdown.wait().await;
        true
    };
    let timeout = async {
        Timer::after(Duration::from_millis(timeout_ms)).await;
        false
    };
    block_on(or(wait, timeout))
}

#[test]
fn trigger_is_idempotent_and_wakes_later_waiters() {
    let shutdown = Shutdown::new();
    assert!(!shutdown.is_triggered());
    shutdown.trigger();
    shutdown.trigger();
    assert!(shutdown.is_triggered());
    assert!(wait_within(&shutdown, 1_000));
}

#[test]
fn trigger_wakes_a_pending_waiter() {
    let shutdown = Shutdown::new();
    let trigger = shutdown.clone();
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        trigger.trigger();
    });
    assert!(wait_within(&shutdown, 2_000));
    handle.join().ok();
    assert!(shutdown.is_triggered());
}

#[test]
fn trigger_wakes_every_waiter() {
    let shutdown = Shutdown::new();
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let waiter = shutdown.clone();
            thread::spawn(move || wait_within(&waiter, 2_000))
        })
        .collect();
    thread::sleep(Duration::from_millis(20));
    shutdown.trigger();
    for handle in handles {
        assert_eq!(handle.join().ok(), Some(true));
    }
}

#[test]
fn dropped_waiter_does_not_trigger() {
    let shutdown = Shutdown::new();
    let outcome = block_on(poll_once(shutdown.wait()));
    assert!(outcome.is_none());
    assert!(!shutdown.is_triggered());
    shutdown.trigger();
    block_on(shutdown.wait());
}

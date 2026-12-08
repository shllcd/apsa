use std::error::Error;

use apsa_core::{Ctx, HeaderName, HeaderValue, Metadata};
use uuid::Uuid;

type TestResult = Result<(), Box<dyn Error>>;

fn header(name: &str, value: &str) -> Result<(HeaderName, HeaderValue), apsa_wire::Error> {
    Ok((HeaderName::parse(name)?, HeaderValue::parse(value)?))
}

#[test]
fn builders_are_copy_on_write() -> TestResult {
    let empty = Ctx::default();
    assert_eq!(empty.service(), "");
    assert_eq!(empty.method(), "");
    assert!(!empty.is_idempotent());
    assert!(empty.deadline().is_none());
    assert!(empty.remaining_ms().is_none());
    assert_eq!(empty.metadata().count(), 0);
    assert!(empty.ext::<u64>().is_none());

    let (name, value) = header("x-request-id", "abc")?;
    let base = Ctx::new().with_service("svc").with_method("call").with_idempotent(true).with_header(name, value);

    assert_eq!(base.service(), "svc");
    assert_eq!(base.method(), "call");
    assert!(base.is_idempotent());
    assert_eq!(base.metadata().count(), 1);

    let reworked = base.with_service("other").with_method("other").with_idempotent(false);
    assert_eq!(reworked.service(), "other");
    assert_eq!(reworked.method(), "other");
    assert!(!reworked.is_idempotent());
    assert_eq!(reworked.metadata().count(), 1);
    assert_eq!(base.service(), "svc");
    assert_eq!(base.request_id(), reworked.request_id());
    Ok(())
}

#[test]
fn request_ids_are_v7_and_ordered() {
    let first = Ctx::new();
    let second = Ctx::new();
    assert_eq!(first.request_id().get_version_num(), 7);
    assert_ne!(first.request_id(), second.request_id());
    assert!(first.request_id() < second.request_id());

    let explicit = Uuid::from_u128(42);
    assert_eq!(first.with_request_id(explicit).request_id(), explicit);
}

#[test]
fn deadline_comes_from_the_timeout() {
    let cx = Ctx::new().with_timeout_ms(1_000);
    assert!(cx.deadline().is_some());
    assert!(cx.remaining_ms().is_some_and(|remaining| remaining > 0 && remaining <= 1_000));

    let expired = cx.with_timeout_ms(0);
    assert!(expired.deadline().is_some());
    assert_eq!(expired.remaining_ms(), Some(0));
}

#[test]
fn extensions_replace_and_stay_type_isolated() {
    let cx = Ctx::new().with_ext(1u64).with_ext(2u32).with_ext(3u64);
    assert_eq!(cx.ext::<u64>(), Some(&3));
    assert_eq!(cx.ext::<u32>(), Some(&2));
    assert!(cx.ext::<u16>().is_none());

    let changed = cx.with_ext(9u32);
    assert_eq!(changed.ext::<u32>(), Some(&9));
    assert_eq!(cx.ext::<u32>(), Some(&2));
}

#[test]
fn metadata_composes_and_replaces() -> TestResult {
    let (kept_name, kept_value) = header("x-apsa-trace", "id")?;
    let (added_name, added_value) = header("authorization", "token")?;

    let mut bulk = Metadata::new();
    bulk.insert(kept_name.clone(), kept_value.clone());

    let cx = Ctx::new()
        .with_header(added_name.clone(), added_value.clone())
        .with_ext(5u8)
        .with_service("svc")
        .with_timeout_ms(500)
        .with_metadata(bulk);

    assert_eq!(cx.header(&kept_name), Some(&kept_value));
    assert_eq!(cx.header(&added_name), None);
    let names: Vec<&str> = cx.metadata().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["x-apsa-trace"]);
    Ok(())
}

#[test]
fn child_resets_identity_and_keeps_context() -> TestResult {
    let (name, value) = header("x-apsa-trace", "trace")?;
    let parent = Ctx::new()
        .with_service("svc")
        .with_method("call")
        .with_idempotent(true)
        .with_timeout_ms(5_000)
        .with_header(name.clone(), value.clone())
        .with_ext(11u32);

    let child = parent.child();
    assert_ne!(child.request_id(), parent.request_id());
    assert_eq!(child.request_id().get_version_num(), 7);
    assert_eq!(child.service(), "");
    assert_eq!(child.method(), "");
    assert!(!child.is_idempotent());
    assert_eq!(child.deadline(), parent.deadline());
    assert_eq!(child.header(&name), Some(&value));
    assert_eq!(child.ext::<u32>(), Some(&11));
    Ok(())
}

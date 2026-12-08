mod support;

use apsa_core::{Code, Ctx, Router, Service};
use futures_lite::future::block_on;

use support::{Alpha, Beta, DupA, DupB, Echo, Tag, body, request};

fn call(router: &Router, service: &str) -> Result<String, apsa_core::RpcError> {
    block_on(router.call(&Ctx::new(), request(service, "call"))).map(body)
}

#[test]
fn dispatches_by_service_name_and_rejects_unknown() {
    let router = Router::new().mount(Alpha).mount(Beta);
    assert_eq!(call(&router, "alpha").ok(), Some("alpha".to_owned()));
    assert_eq!(call(&router, "beta").ok(), Some("beta".to_owned()));

    let error = call(&router, "missing").err();
    assert!(error.is_some_and(|error| error.code() == Code::Unimplemented));
}

#[test]
fn last_mount_wins() {
    let direct = Router::new().mount(DupA).mount(DupB);
    assert_eq!(call(&direct, "dup").ok(), Some("dup-b".to_owned()));
    let reversed = Router::new().mount(DupB).mount(DupA);
    assert_eq!(call(&reversed, "dup").ok(), Some("dup-a".to_owned()));
}

#[test]
fn merge_is_a_right_biased_union() {
    let merged = Router::new().mount(Alpha).mount(DupA).merge(Router::new().mount(Beta).mount(DupB));
    assert_eq!(call(&merged, "alpha").ok(), Some("alpha".to_owned()));
    assert_eq!(call(&merged, "beta").ok(), Some("beta".to_owned()));
    assert_eq!(call(&merged, "dup").ok(), Some("dup-b".to_owned()));
}

#[test]
fn layers_wrap_in_declaration_order() {
    let router = Router::new().mount(Echo).layer(Tag("auth")).layer(Tag("trace"));
    assert_eq!(call(&router, "echo").ok(), Some("0authtrace".to_owned()));
}

#[test]
fn merge_keeps_each_routers_layers() {
    let internal = Router::new().mount(Alpha);
    let public = Router::new().mount(Beta).layer(Tag("public"));
    let merged = internal.merge(public);
    assert_eq!(call(&merged, "beta").ok(), Some("betapublic".to_owned()));
    assert_eq!(call(&merged, "alpha").ok(), Some("alpha".to_owned()));

    let host = Router::new().mount(Beta).layer(Tag("host"));
    let merged = host.merge(Router::new().mount(Alpha));
    assert_eq!(call(&merged, "beta").ok(), Some("betahost".to_owned()));
    assert_eq!(call(&merged, "alpha").ok(), Some("alpha".to_owned()));
}

#[test]
fn routes_mounted_after_a_layer_stay_unlayered() {
    let router = Router::new().mount(Alpha).layer(Tag("early")).mount(Beta);
    assert_eq!(call(&router, "alpha").ok(), Some("alphaearly".to_owned()));
    assert_eq!(call(&router, "beta").ok(), Some("beta".to_owned()));
}

#[test]
fn layering_a_clone_leaves_the_original_alone() {
    let base = Router::new().mount(Alpha);
    let layered = base.clone().layer(Tag("clone"));
    assert_eq!(call(&base, "alpha").ok(), Some("alpha".to_owned()));
    assert_eq!(call(&layered, "alpha").ok(), Some("alphaclone".to_owned()));
}

#![expect(dead_code, reason = "test harness")]

use std::future::Future;

mod apsa {
    pub use ::apsa::*;
}

mod common {
    include!("generated/common.rs");
}

mod notes {
    include!("generated/notes.rs");
}

mod numbers {
    include!("generated/numbers.rs");
}

use apsa::codec::{from_slice, to_vec};
use apsa::{CallError, Channel, Code, Ctx, Router};
use common::{Page, PageReq};
use notes::{CreateNoteReq, Note, NoteError, NotesClient, NotesServer, NotesService, Visibility};

struct NotesImpl;

impl NotesService for NotesImpl {
    async fn list(&self, cx: &Ctx, req: PageReq) -> Result<Page<Note>, apsa::RpcError> {
        let next = cx.is_idempotent().then(|| format!("{}:{}", cx.service(), cx.method()));
        Ok(Page { items: vec![Note { title: format!("{}", req.limit), ..note() }], next })
    }

    async fn create(&self, _cx: &Ctx, req: CreateNoteReq) -> Result<Note, CallError<NoteError>> {
        if req.title == "missing" {
            return Err(CallError::Domain(NoteError::NotFound { id: uuid::Uuid::nil() }));
        }
        Err(CallError::Rpc(apsa::RpcError::new(Code::Internal, "nope")))
    }
}

fn note() -> Note {
    Note { id: uuid::Uuid::nil(), title: "note".to_owned(), visibility: Visibility::Private, created: 1, updated: None }
}

#[derive(apsa_codec::Encode, apsa_codec::Decode)]
struct PageReqMirror {
    limit: u32,
    cursor: Option<String>,
}

fn block_on<F: Future>(future: F) -> F::Output {
    futures_lite::future::block_on(future)
}

#[test]
fn generated_struct_matches_derive_bytes() {
    let req = PageReq { limit: 7, cursor: Some("abc".to_owned()) };
    let mirror = PageReqMirror { limit: 7, cursor: Some("abc".to_owned()) };
    assert_eq!(to_vec(&req), to_vec(&mirror));
    let decoded: PageReqMirror = from_slice(&to_vec(&req)).expect("mirror decodes");
    assert_eq!(decoded.limit, 7);
    assert_eq!(decoded.cursor.as_deref(), Some("abc"));
}

#[test]
fn defaults_decode_from_an_empty_frame() {
    let req: PageReq = from_slice(&[0]).expect("empty frame");
    assert_eq!(req.limit, 50);
    assert_eq!(req.cursor, None);
}

#[test]
fn trailing_bytes_inside_a_frame_are_ignored() {
    let mut writer = apsa::codec::wire::Writer::new();
    writer.frame(0, |writer| {
        apsa::codec::Encode::encode(&1u32, writer);
        writer.byte(0xff);
    });
    let req: PageReq = from_slice(&writer.into_vec()).expect("trailing bytes inside the frame are ignored");
    assert_eq!(req.limit, 1);
}

#[test]
fn unknown_enum_values_round_trip() {
    let bytes = vec![0x0a];
    let value: Visibility = from_slice(&bytes).expect("unknown enum");
    assert!(matches!(value, Visibility::Unknown(5)));
    assert_eq!(to_vec(&value), bytes);
}

#[test]
fn unknown_union_variants_round_trip() {
    let bytes = vec![9 << 1 | 1, 2, 0xaa];
    let value: NoteError = from_slice(&bytes).expect("unknown union");
    match &value {
        NoteError::Unknown { id, payload } => {
            assert_eq!(*id, 9);
            assert_eq!(&payload[..], &[2, 0xaa]);
        }
        _ => panic!("expected unknown variant"),
    }
    assert_eq!(to_vec(&value), bytes);
}

#[test]
fn client_and_server_round_trip() {
    let server = NotesServer::new(NotesImpl);
    let client = NotesClient::new(Channel::in_process(Router::new().mount(server)));
    let page = block_on(client.list(&Ctx::new(), PageReq { limit: 3, cursor: None })).expect("list");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].title, "3");
    assert_eq!(page.next.as_deref(), Some("notes.v1.Notes:List"));
}

#[test]
fn domain_errors_are_reconstructed() {
    let server = NotesServer::new(NotesImpl);
    let client = NotesClient::new(Channel::in_process(Router::new().mount(server)));
    let request =
        CreateNoteReq { title: "missing".to_owned(), visibility: Visibility::Public, tags: Vec::new(), body: bytes::Bytes::new() };
    let error = block_on(client.create(&Ctx::new(), request)).expect_err("domain error");
    match error {
        CallError::Domain(NoteError::NotFound { id }) => assert_eq!(id, uuid::Uuid::nil()),
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn rpc_errors_survive_the_round_trip() {
    let server = NotesServer::new(NotesImpl);
    let client = NotesClient::new(Channel::in_process(Router::new().mount(server)));
    let request = CreateNoteReq { title: "other".to_owned(), visibility: Visibility::Public, tags: Vec::new(), body: bytes::Bytes::new() };
    let error = block_on(client.create(&Ctx::new(), request)).expect_err("rpc error");
    match error {
        CallError::Rpc(error) => assert_eq!(error.code(), Code::Internal),
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn unknown_methods_are_unimplemented() {
    use apsa::Service;

    let server = NotesServer::new(NotesImpl);
    let request = apsa::wire::Request {
        service: notes::NOTES_SERVICE.to_owned(),
        method: "Nope".to_owned(),
        method_id: None,
        request_id: None,
        timeout_ms: None,
        headers: apsa::Metadata::new(),
        body: bytes::Bytes::new(),
    };
    let error = block_on(server.call(&Ctx::new(), request)).expect_err("unknown method");
    assert_eq!(error.code(), Code::Unimplemented);
}

#[test]
fn unknown_services_are_not_found() {
    use apsa::Service;

    let server = NotesServer::new(NotesImpl);
    let request = apsa::wire::Request {
        service: "other.Service".to_owned(),
        method: "List".to_owned(),
        method_id: Some(1),
        request_id: None,
        timeout_ms: None,
        headers: apsa::Metadata::new(),
        body: bytes::Bytes::new(),
    };
    let error = block_on(server.call(&Ctx::new(), request)).expect_err("unknown service");
    assert_eq!(error.code(), Code::NotFound);
}

#[test]
fn enums_and_unions_are_reachable_through_the_codec() {
    let error = NoteError::QuotaExceeded { limit: 9 };
    let bytes = to_vec(&error);
    let decoded: NoteError = from_slice(&bytes).expect("union");
    assert_eq!(decoded, error);
    let note = note();
    let decoded: Note = from_slice(&to_vec(&note)).expect("note");
    assert_eq!(decoded, note);
    let req =
        CreateNoteReq { title: "t".to_owned(), visibility: Visibility::Public, tags: vec!["a".to_owned()], body: bytes::Bytes::new() };
    let decoded: CreateNoteReq = from_slice(&to_vec(&req)).expect("create");
    assert_eq!(decoded, req);
}

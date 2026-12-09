#![expect(dead_code, reason = "test harness")]

mod apsa {
    pub use apsa_codec as codec;
    pub use apsa_db as db;

    pub type Bytes = ::std::vec::Vec<u8>;
    pub type Timestamp = u64;
    pub type Uuid = uuid::Uuid;
}

mod migrations {
    pub fn migrator() -> crate::apsa::db::Migrator {
        crate::apsa::db::Migrator::new(::std::vec::Vec::new())
    }
}

mod blog {
    include!("generated/blog.rs");
}

use apsa::Uuid;
use blog::PostState;
use blog::db::{jobs, posts, users};

fn new_post(id: Uuid) -> posts::NewRow {
    posts::NewRow { id, author: id, slug: "slug".to_owned(), title: "title".to_owned(), created: 1, changed: 2 }
}

fn patch_post(id: Uuid) -> posts::Patch {
    posts::Patch { author: Some(id), slug: None, title: None, state: None, created: None, changed: None, cover: None, tags: None }
}

#[test]
fn descriptors_match_the_schema() {
    assert_eq!(users::TABLE.name, "users");
    assert_eq!(users::TABLE.primary_field().map(|field| field.name), Some("id"));
    assert_eq!(posts::TABLE.name, "posts");
    assert_eq!(posts::INDEXES.len(), 4);
    assert_eq!(posts::INDEXES[0].name, "by_slug");
    assert!(posts::INDEXES[0].is_unique);
    assert_eq!(posts::INDEXES[0].keys[0].field, 3);
    assert_eq!(posts::INDEXES[1].keys.len(), 2);
    assert_eq!(posts::INDEXES[1].keys[0].field, 2);
    assert_eq!(posts::INDEXES[1].keys[1].field, 6);
    assert!(!posts::INDEXES[1].is_unique);
    assert!(posts::INDEXES[3].keys[0].is_multi);
    assert_eq!(posts::BUCKETS.len(), 2);
    assert_eq!(posts::BUCKETS[0].name, "body");
    assert_eq!(posts::BUCKETS[0].max_bytes, Some(4 * 1024 * 1024));
    assert_eq!(posts::REFERENCES.len(), 1);
    assert_eq!(posts::REFERENCES[0].table, "users");
    assert!(posts::REFERENCES[0].cascade);
    assert_eq!(jobs::SEND_WELCOME.queue, "Jobs");
    assert_eq!(jobs::SEND_WELCOME.ordinal, 1);
    assert_eq!(jobs::SEND_WELCOME.max_retries, 5);
    assert_eq!(jobs::SEND_WELCOME.dedup_field, Some(1));
    assert_eq!(jobs::MAKE_THUMBNAIL.lease_ms, 300_000);
}

#[test]
fn new_row_and_patch_shapes_match_their_fields() {
    let id = Uuid::nil();
    let row = new_post(id);
    assert_eq!(row.slug, "slug");
    let patch = patch_post(id);
    assert_eq!(patch.author, Some(id));
    let empty = users::Patch { email: None, created: None };
    assert!(empty.email.is_none());
}

#[test]
fn row_codecs_round_trip() {
    let id = Uuid::nil();
    let row = posts::Row {
        id,
        author: id,
        slug: "slug".to_owned(),
        title: "title".to_owned(),
        state: PostState::Published,
        created: 1,
        changed: 2,
        cover: Some(vec![1, 2, 3]),
        tags: vec!["a".to_owned()],
    };
    let bytes = apsa::codec::to_vec(&row);
    let decoded: posts::Row = apsa::codec::from_slice(&bytes).expect("row");
    assert_eq!(decoded, row);
}

fn store_path(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("apsa-build-{name}-{}.redb", Uuid::now_v7()));
    let _ = std::fs::remove_file(&path);
    path
}

#[test]
fn generated_tables_work_with_the_real_store() {
    let path = store_path("round-trip");
    let store = blog::db::open(&path).expect("open");
    let id = Uuid::now_v7();
    let user = users::NewRow { id, email: "a@b".to_owned(), created: 1 };
    let written = futures_lite::future::block_on(store.write(move |tx| {
        let user = users::insert(tx, user)?;
        let post = posts::insert(tx, new_post(id))?;
        posts::body::put(tx, &id, b"body")?;
        let pushed = jobs::send_welcome(tx, jobs::SendWelcome { user_id: id, email: "a@b".to_owned() })?;
        Ok((user, post, pushed))
    }))
    .expect("write");
    assert_eq!(written.0.id, id);
    assert_eq!(written.1.state, PostState::Draft);
    assert_eq!(written.2, apsa::db::PushOutcome::Inserted);

    let mut post = posts::Row {
        id,
        author: id,
        slug: "slug".to_owned(),
        title: "title".to_owned(),
        state: PostState::Draft,
        created: 1,
        changed: 2,
        cover: Some(vec![1, 2, 3]),
        tags: vec!["tag".to_owned()],
    };
    futures_lite::future::block_on(store.write({
        let post = post.clone();
        move |tx| posts::upsert(tx, &post)
    }))
    .expect("upsert");
    post.tags.push("other".to_owned());
    futures_lite::future::block_on(store.write({
        let post = post.clone();
        move |tx| posts::upsert(tx, &post)
    }))
    .expect("second upsert");
    futures_lite::future::block_on(store.write(move |tx| {
        let patch = posts::Patch { cover: Some(None), ..posts::Patch::default() };
        posts::patch(tx, &id, patch)?;
        Ok(())
    }))
    .expect("patch");

    let read = store
        .read(|reader| {
            let user = users::get(reader, &id)?.expect("user");
            let post = posts::by_slug(reader, "slug")?.expect("post");
            let body = posts::body::get(reader, &id)?.expect("body");
            let tagged = posts::by_tag(reader, "tag")?.collect(2)?;
            let feed = posts::by_feed(reader, &PostState::Draft)?.collect(2)?;
            let health = jobs::health(reader)?;
            Ok((user, post, body, tagged, feed, health))
        })
        .expect("read");
    assert_eq!(read.0.email, "a@b");
    assert_eq!(read.1.title, "title");
    assert_eq!(read.1.tags, vec!["tag".to_owned(), "other".to_owned()]);
    assert_eq!(read.1.cover, None);
    assert_eq!(read.2, b"body");
    assert_eq!(read.3.len(), 1);
    assert_eq!(read.4.len(), 1);
    assert_eq!(read.5.pending, 1);
    assert_eq!(read.5.scheduled, 0);
}

struct TestWorker;

impl jobs::JobsWorker for TestWorker {
    async fn send_welcome(&self, _cx: &apsa::db::JobCx, _job: jobs::SendWelcome) -> apsa::db::JobResult {
        Ok(())
    }

    async fn make_thumbnail(&self, _cx: &apsa::db::JobCx, _job: jobs::MakeThumbnail) -> apsa::db::JobResult {
        Ok(())
    }
}

#[test]
fn generated_runner_implements_the_worker_contract() {
    fn assert_worker<W: apsa::db::Worker>(_worker: W) {}
    assert_worker(jobs::JobsRunner::new(TestWorker).concurrency(2).poll_interval_ms(10));
}

#[test]
fn job_types_round_trip() {
    let job = jobs::MakeThumbnail { post_id: Uuid::nil(), width: 320 };
    let bytes = apsa::codec::to_vec(&job);
    let decoded: jobs::MakeThumbnail = apsa::codec::from_slice(&bytes).expect("job");
    assert_eq!(decoded, job);
}

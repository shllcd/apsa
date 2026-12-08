#![expect(dead_code, reason = "test harness")]

mod apsa {
    pub use apsa_codec as codec;
    use std::marker::PhantomData;
    pub type Bytes = ::std::vec::Vec<u8>;
    pub type Timestamp = u64;
    pub type Uuid = uuid::Uuid;

    pub mod db {
        use std::path::Path;

        use super::PhantomData;

        #[derive(Debug)]
        pub struct Error;

        pub type Result<T> = ::core::result::Result<T, Error>;

        pub trait Reader {}
        pub struct WriteTx<'a>(PhantomData<&'a ()>);
        pub struct Store;
        pub struct Migrator;
        pub struct Deleted;
        pub struct PushOutcome;
        pub struct QueueHealth;
        pub struct JobCx;
        pub struct JobResult;
        pub struct Cursor<'a, T>(PhantomData<(&'a (), T)>);

        #[derive(Default)]
        pub struct OpenOptions;

        #[derive(Default)]
        pub struct PushOptions;

        impl Store {
            pub fn open_writer(_: impl AsRef<Path>, _: OpenOptions) -> Result<Self> {
                Err(Error)
            }
        }

        pub fn get<R>(_: &impl Reader, _: &crate::blog::db::TableDescriptor, _: &impl Sized) -> Result<Option<R>> {
            Err(Error)
        }

        pub fn exists(_: &impl Reader, _: &crate::blog::db::TableDescriptor, _: &impl Sized) -> Result<bool> {
            Err(Error)
        }

        pub fn count(_: &impl Reader, _: &crate::blog::db::TableDescriptor) -> Result<u64> {
            Err(Error)
        }

        pub fn all<'a, R>(_: &'a impl Reader, _: &crate::blog::db::TableDescriptor) -> Result<Cursor<'a, R>> {
            Err(Error)
        }

        pub fn insert<R, N>(_: &mut WriteTx<'_>, _: &crate::blog::db::TableDescriptor, _: N) -> Result<R> {
            Err(Error)
        }

        pub fn upsert<R, N>(_: &mut WriteTx<'_>, _: &crate::blog::db::TableDescriptor, _: N) -> Result<R> {
            Err(Error)
        }

        pub fn patch<R, P>(_: &mut WriteTx<'_>, _: &crate::blog::db::TableDescriptor, _: &impl Sized, _: P) -> Result<R> {
            Err(Error)
        }

        pub fn delete(_: &mut WriteTx<'_>, _: &crate::blog::db::TableDescriptor, _: &impl Sized) -> Result<Deleted> {
            Err(Error)
        }

        pub fn find<'a, R>(
            _: &'a impl Reader,
            _: &crate::blog::db::TableDescriptor,
            _: &crate::blog::db::IndexDescriptor,
            _: &impl Sized,
        ) -> Result<Cursor<'a, R>> {
            Err(Error)
        }

        pub fn find_one<R>(
            _: &impl Reader,
            _: &crate::blog::db::TableDescriptor,
            _: &crate::blog::db::IndexDescriptor,
            _: &impl Sized,
        ) -> Result<Option<R>> {
            Err(Error)
        }

        pub fn bucket_get(
            _: &impl Reader,
            _: &crate::blog::db::TableDescriptor,
            _: &crate::blog::db::BucketDescriptor,
            _: &impl Sized,
        ) -> Result<Option<Vec<u8>>> {
            Err(Error)
        }

        pub fn bucket_put(
            _: &mut WriteTx<'_>,
            _: &crate::blog::db::TableDescriptor,
            _: &crate::blog::db::BucketDescriptor,
            _: &impl Sized,
            _: &[u8],
        ) -> Result<()> {
            Err(Error)
        }

        pub fn bucket_delete(
            _: &mut WriteTx<'_>,
            _: &crate::blog::db::TableDescriptor,
            _: &crate::blog::db::BucketDescriptor,
            _: &impl Sized,
        ) -> Result<bool> {
            Err(Error)
        }

        pub fn bucket_count(_: &impl Reader, _: &crate::blog::db::TableDescriptor, _: &crate::blog::db::BucketDescriptor) -> Result<u64> {
            Err(Error)
        }

        pub fn push<J>(_: &mut WriteTx<'_>, _: &crate::blog::db::JobDescriptor, _: J, _: PushOptions) -> Result<PushOutcome> {
            Err(Error)
        }

        pub fn queue_health(_: &impl Reader, _: &str) -> Result<QueueHealth> {
            Err(Error)
        }
    }
}

mod migrations {
    pub fn migrator() -> crate::apsa::db::Migrator {
        crate::apsa::db::Migrator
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
    assert_eq!(users::TABLE.primary_key, "id");
    assert_eq!(posts::TABLE.name, "posts");
    assert_eq!(posts::INDEXES.len(), 4);
    assert_eq!(posts::INDEXES[0].name, "by_slug");
    assert!(posts::INDEXES[0].is_unique);
    assert_eq!(posts::INDEXES[0].keys[0].field, "slug");
    assert_eq!(posts::INDEXES[1].keys.len(), 2);
    assert_eq!(posts::INDEXES[1].keys[0].field, "author");
    assert_eq!(posts::INDEXES[1].keys[1].field, "created");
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
    assert_eq!(jobs::SEND_WELCOME.dedup_field, Some("user_id"));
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

#[test]
fn job_types_round_trip() {
    let job = jobs::MakeThumbnail { post_id: Uuid::nil(), width: 320 };
    let bytes = apsa::codec::to_vec(&job);
    let decoded: jobs::MakeThumbnail = apsa::codec::from_slice(&bytes).expect("job");
    assert_eq!(decoded, job);
}

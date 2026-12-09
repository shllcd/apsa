mod support;

use std::sync::mpsc;

use apsa_db::{
    ConflictKind, CursorToken, Deleted, Error, OpenOptions, Store, all, bucket_count, bucket_delete, bucket_get, bucket_put, count, delete,
    exists, find, find_one, get, insert, patch, upsert,
};
use futures_lite::future::block_on;
use support::*;
use uuid::Uuid;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn user(n: u128, email: &str) -> User {
    User { id: uuid(n), email: email.to_owned(), created: u64::try_from(n).unwrap_or(0), team: None }
}

#[test]
fn store_is_gated_until_migrations_run() {
    let directory = TempDir::new("gate");
    let store = open(&directory.store());
    assert!(store.is_gated());
    assert!(matches!(store.read(|tx| count(tx, &USERS)), Err(Error::SchemaDrift { .. })));
    let applied = block_on(migrated_migrator().up(&store)).expect("migrate");
    assert_eq!(applied, vec![1, 2]);
    assert!(!store.is_gated());
    assert_eq!(store.read(|tx| count(tx, &USERS)).expect("count"), 0);
}

#[test]
fn rows_and_indexes_work() {
    let directory = TempDir::new("rows");
    let store = open_migrated(&directory.store());
    let alice = user(1, "alice@example.com");
    let bob = user(2, "bob@example.com");

    block_on(store.write({
        let alice = alice.clone();
        let bob = bob.clone();
        move |tx| {
            insert::<User>(tx, &USERS, NewUser { id: alice.id, email: alice.email.clone(), created: alice.created, team: None })?;
            insert::<User>(tx, &USERS, NewUser { id: bob.id, email: bob.email.clone(), created: bob.created, team: None })?;
            Ok(())
        }
    }))
    .expect("insert");

    assert_eq!(store.read(|tx| count(tx, &USERS)).expect("count"), 2);
    assert_eq!(store.read(|tx| get::<User>(tx, &USERS, &alice.id)).expect("get"), Some(alice.clone()));
    assert!(store.read(|tx| exists(tx, &USERS, alice.id)).expect("exists"));
    assert_eq!(
        store.read(|tx| find_one::<User>(tx, &USERS, &USERS.indexes[0], &("alice@example.com".to_owned(),))).expect("find_one"),
        Some(alice.clone())
    );

    let duplicate = block_on(store.write({
        let alice = alice.clone();
        move |tx| insert::<User>(tx, &USERS, NewUser { id: alice.id, email: alice.email, created: 0, team: None })
    }))
    .expect_err("duplicate");
    assert!(matches!(duplicate, Error::Conflict(ConflictKind::DuplicatePrimaryKey { ref table }) if table == "users"));

    let conflict = block_on(store.write(move |tx| {
        insert::<User>(tx, &USERS, NewUser { id: uuid(9), email: "alice@example.com".to_owned(), created: 0, team: None })
    }))
    .expect_err("unique");
    assert!(
        matches!(conflict, Error::Conflict(ConflictKind::UniqueViolation { ref table, ref index }) if table == "users" && index == "by_email")
    );

    let patched = block_on(store.write({
        let id = alice.id;
        move |tx| patch::<User>(tx, &USERS, &id, UserPatch { email: Some("alice@new.example".to_owned()), team: None })
    }))
    .expect("patch");
    assert_eq!(patched.email, "alice@new.example");
    assert_eq!(
        store.read(|tx| find_one::<User>(tx, &USERS, &USERS.indexes[0], &("alice@example.com".to_owned(),))).expect("old index"),
        None
    );
    assert!(
        store.read(|tx| find_one::<User>(tx, &USERS, &USERS.indexes[0], &("alice@new.example".to_owned(),))).expect("new index").is_some()
    );

    let missing = block_on(store.write(|tx| patch::<User>(tx, &USERS, &uuid(99), UserPatch::default()))).expect_err("missing");
    assert!(matches!(missing, Error::NotFound));
}

#[test]
fn post_indexes_and_multi_parts() {
    let directory = TempDir::new("posts");
    let store = open_migrated(&directory.store());
    let author = uuid(1);
    block_on(store.write(move |tx| {
        insert::<User>(tx, &USERS, NewUser { id: author, email: "a@example.com".to_owned(), created: 0, team: None })?;
        insert::<Post>(tx, &POSTS, NewPost { id: uuid(10), author, title: "first".to_owned() })?;
        insert::<Post>(tx, &POSTS, NewPost { id: uuid(11), author, title: "second".to_owned() })?;
        Ok(())
    }))
    .expect("seed");

    block_on(store.write(move |tx| {
        patch::<Post>(
            tx,
            &POSTS,
            &uuid(10),
            PostPatch { title: None, score: Some(5), tags: Some(vec!["rust".to_owned(), "db".to_owned()]) },
        )?;
        patch::<Post>(tx, &POSTS, &uuid(11), PostPatch { title: None, score: Some(1), tags: Some(vec!["rust".to_owned()]) })?;
        Ok(())
    }))
    .expect("patch");

    let ordered = store
        .read(|tx| {
            let cursor = find::<Post>(tx, &POSTS, &POSTS.indexes[1], &(author,))?;
            cursor.collect(10)
        })
        .expect("by author");
    assert_eq!(ordered.iter().map(|post| post.score).collect::<Vec<_>>(), vec![1, 5]);

    let tagged = store
        .read(|tx| {
            let cursor = find::<Post>(tx, &POSTS, &POSTS.indexes[2], &("rust",))?;
            cursor.collect(10)
        })
        .expect("by tag");
    assert_eq!(tagged.len(), 2);

    let unique = block_on(store.write(move |tx| insert::<Post>(tx, &POSTS, NewPost { id: uuid(12), author, title: "first".to_owned() })))
        .expect_err("unique title");
    assert!(
        matches!(unique, Error::Conflict(ConflictKind::UniqueViolation { ref table, ref index }) if table == "posts" && index == "by_title")
    );

    let none = store.read(|tx| find::<Post>(tx, &POSTS, &POSTS.indexes[2], &("absent",))?.collect(10)).expect("empty collect");
    assert!(none.is_empty());
}

#[test]
fn delete_cascades_and_clears_entries() {
    let directory = TempDir::new("cascade");
    let store = open_migrated(&directory.store());
    let author = uuid(1);
    block_on(store.write(move |tx| {
        insert::<User>(tx, &USERS, NewUser { id: author, email: "a@example.com".to_owned(), created: 0, team: None })?;
        for (n, title) in [(10u128, "one"), (11, "two")] {
            insert::<Post>(tx, &POSTS, NewPost { id: uuid(n), author, title: title.to_owned() })?;
            bucket_put(tx, &POSTS, &POSTS.buckets[0], &uuid(n), b"body")?;
        }
        Ok(())
    }))
    .expect("seed");

    let deleted = block_on(store.write(move |tx| delete(tx, &USERS, author))).expect("delete");
    assert_eq!(deleted, Deleted { rows: 1, cascaded: 2 });
    assert_eq!(store.read(|tx| count(tx, &POSTS)).expect("posts"), 0);
    assert_eq!(store.read(|tx| count(tx, &USERS)).expect("users"), 0);
    assert_eq!(store.read(|tx| bucket_count(tx, &POSTS, &POSTS.buckets[0])).expect("bucket count"), 0);
    let tagged = store.read(|tx| find::<Post>(tx, &POSTS, &POSTS.indexes[2], &("rust",))?.collect(10)).expect("tag collect");
    assert!(tagged.is_empty());

    let absent = block_on(store.write(move |tx| delete(tx, &USERS, author))).expect_err("absent");
    assert!(matches!(absent, Error::NotFound));
}

#[test]
fn buckets_enforce_limits_and_follow_rows() {
    let directory = TempDir::new("buckets");
    let store = open_migrated(&directory.store());
    let id = uuid(1);
    block_on(store.write(move |tx| {
        insert::<User>(tx, &USERS, NewUser { id, email: "a@example.com".to_owned(), created: 0, team: None })?;
        insert::<Post>(tx, &POSTS, NewPost { id, author: id, title: "p".to_owned() })?;
        bucket_put(tx, &POSTS, &POSTS.buckets[0], &id, b"small")?;
        Ok(())
    }))
    .expect("seed");
    assert_eq!(store.read(|tx| bucket_get(tx, &POSTS, &POSTS.buckets[0], &id)).expect("get").as_deref(), Some(b"small".as_slice()));
    assert_eq!(store.read(|tx| bucket_count(tx, &POSTS, &POSTS.buckets[0])).expect("count"), 1);

    let too_big = block_on(store.write(move |tx| bucket_put(tx, &POSTS, &POSTS.buckets[0], &id, &vec![0u8; 2048]))).expect_err("limit");
    assert!(matches!(too_big, Error::InvalidInput { .. }));

    assert!(block_on(store.write(move |tx| bucket_delete(tx, &POSTS, &POSTS.buckets[0], &id))).expect("delete"));
    assert!(!block_on(store.write(move |tx| bucket_delete(tx, &POSTS, &POSTS.buckets[0], &id))).expect("delete again"));
}

#[test]
fn write_closures_see_earlier_overlays_and_failures_leave_no_trace() {
    let directory = TempDir::new("isolation");
    let store = open_migrated(&directory.store());
    let id = uuid(1);
    let first = store.write(move |tx| {
        insert::<User>(tx, &USERS, NewUser { id, email: "a@example.com".to_owned(), created: 0, team: None })?;
        Ok(())
    });
    let second = store.write(move |tx| {
        assert!(get::<User>(tx, &USERS, &id)?.is_some());
        insert::<User>(tx, &USERS, NewUser { id: uuid(2), email: "b@example.com".to_owned(), created: 0, team: None })?;
        Ok(())
    });
    block_on(async {
        let (a, b) = futures_lite::future::zip(first, second).await;
        a.expect("first");
        b.expect("second");
    });

    let failed = block_on(store.write(move |tx| {
        insert::<User>(tx, &USERS, NewUser { id: uuid(3), email: "c@example.com".to_owned(), created: 0, team: None })?;
        Err::<(), _>(Error::InvalidInput { reason: "rollback".to_owned() })
    }))
    .expect_err("closure error");
    assert!(matches!(failed, Error::InvalidInput { .. }));
    assert_eq!(store.read(|tx| get::<User>(tx, &USERS, &uuid(3))).expect("get"), None);

    let panicked = block_on(store.write(move |_tx| -> apsa_db::Result<()> {
        panic!("closure panic");
    }))
    .expect_err("panic");
    assert!(matches!(panicked, Error::Panicked));
    assert_eq!(store.read(|tx| count(tx, &USERS)).expect("count"), 2);
}

#[test]
fn read_transaction_is_a_stable_snapshot() {
    let directory = TempDir::new("snapshot");
    let store = open_migrated(&directory.store());
    block_on(
        store.write(move |tx| {
            insert::<User>(tx, &USERS, NewUser { id: uuid(1), email: "a@example.com".to_owned(), created: 0, team: None })
        }),
    )
    .expect("seed");

    let (ready_tx, ready_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let writer = {
        let store = store.clone();
        std::thread::spawn(move || {
            ready_rx.recv().expect("ready");
            block_on(store.write(move |tx| {
                insert::<User>(tx, &USERS, NewUser { id: uuid(2), email: "b@example.com".to_owned(), created: 0, team: None })
            }))
            .expect("write");
            done_tx.send(()).expect("done");
        })
    };
    let snapshot = store
        .read(move |tx| {
            let before = count(tx, &USERS)?;
            ready_tx.send(()).expect("signal");
            done_rx.recv().expect("write completed");
            let after = count(tx, &USERS)?;
            Ok((before, after))
        })
        .expect("read");
    writer.join().expect("join");
    assert_eq!(snapshot, (1, 1));
    assert_eq!(store.read(|tx| count(tx, &USERS)).expect("fresh"), 2);
}

#[test]
fn cursors_page_both_directions_and_validate_tokens() {
    let directory = TempDir::new("cursors");
    let store = open_migrated(&directory.store());
    block_on(store.write(move |tx| {
        for n in 1..=5u128 {
            insert::<User>(tx, &USERS, NewUser { id: uuid(n), email: format!("{n}@example.com"), created: 0, team: None })?;
        }
        Ok(())
    }))
    .expect("seed");

    let page = store.read(|tx| all::<User>(tx, &USERS)?.page(2)).expect("page");
    assert_eq!(page.items.len(), 2);
    let token = page.next.expect("token");
    let page2 = store.read(|tx| all::<User>(tx, &USERS)?.after(&token).page(2)).expect("page2");
    assert_eq!(page2.items.len(), 2);
    assert_ne!(page2.items[0].id, page.items[0].id);

    let reverse = store.read(|tx| all::<User>(tx, &USERS)?.reverse().collect(10)).expect("reverse");
    assert!(reverse.windows(2).all(|pair| pair[0].id > pair[1].id));

    let token = CursorToken::parse(token.as_str()).expect("parse");
    let wrong_scope = store.read(|tx| find::<Post>(tx, &POSTS, &POSTS.indexes[1], &(uuid(1),))?.after(&token).page(1));
    assert!(matches!(wrong_scope, Err(Error::InvalidInput { .. })));

    let zero = store.read(|tx| all::<User>(tx, &USERS)?.collect(0)).expect_err("zero");
    assert!(matches!(zero, Error::InvalidInput { .. }));
    assert!(CursorToken::parse("!!!").is_err());
}

#[test]
fn readers_and_writers_share_one_file() {
    let directory = TempDir::new("reader");
    let writer = open_migrated(&directory.store());
    let reader = Store::open_reader(directory.store(), &SCHEMA, OpenOptions::default()).expect("reader");
    assert!(reader.is_reader());
    assert!(!reader.is_gated());
    assert!(matches!(block_on(reader.write(|_| Ok(()))), Err(Error::ReadOnly)));
    block_on(
        writer.write(move |tx| {
            insert::<User>(tx, &USERS, NewUser { id: uuid(1), email: "a@example.com".to_owned(), created: 0, team: None })
        }),
    )
    .expect("write");
    let seen = reader.read(|tx| count(tx, &USERS)).expect("reader count");
    assert_eq!(seen, 1);
    let counters = writer.counters();
    assert!(counters.writes >= 2);
    assert!(counters.commits >= 2);
    assert!(writer.close().is_ok());
    assert!(writer.close().is_ok());
}

#[test]
fn upsert_replaces_entries() {
    let directory = TempDir::new("upsert");
    let store = open_migrated(&directory.store());
    let id = uuid(1);
    block_on(store.write(move |tx| {
        let user = User { id, email: "a@example.com".to_owned(), created: 0, team: None };
        upsert(tx, &USERS, &user)?;
        let changed = User { email: "b@example.com".to_owned(), ..user };
        upsert(tx, &USERS, &changed)?;
        Ok(())
    }))
    .expect("upsert");
    assert_eq!(store.read(|tx| count(tx, &USERS)).expect("count"), 1);
    assert!(store.read(|tx| find_one::<User>(tx, &USERS, &USERS.indexes[0], &("b@example.com".to_owned(),))).expect("index").is_some());
    assert!(store.read(|tx| find_one::<User>(tx, &USERS, &USERS.indexes[0], &("a@example.com".to_owned(),))).expect("index").is_none());
}

#[derive(Debug, PartialEq, Eq)]
struct DomainError;

impl From<Error> for DomainError {
    fn from(_error: Error) -> Self {
        Self
    }
}

#[test]
fn typed_errors_pass_through_try_read_and_try_write() {
    let directory = TempDir::new("typed");
    let store = open_migrated(&directory.store());
    let read: std::result::Result<(), DomainError> = store.try_read(|_tx| Err(DomainError));
    assert_eq!(read, Err(DomainError));
    let write: std::result::Result<(), DomainError> = block_on(store.try_write(|_tx| Err(DomainError)));
    assert_eq!(write, Err(DomainError));
    let success: std::result::Result<u8, DomainError> = block_on(store.try_write(|_tx| Ok(7u8)));
    assert_eq!(success, Ok(7));
}

#[test]
fn write_timeouts_are_reported() {
    let directory = TempDir::new("timeout");
    let store = open_migrated(&directory.store());
    let timed_out = block_on(store.write_with_timeout_ms(0, |_tx| Ok(())));
    assert!(matches!(timed_out, Err(Error::WriteTimeout)));
    let completed = block_on(store.write_with_timeout_ms(5_000, |_tx| Ok(1u8)));
    assert!(matches!(completed, Ok(1)));
}

#[test]
fn open_options_are_validated() {
    let directory = TempDir::new("options");
    let invalid = OpenOptions { cache_bytes: 0, ..OpenOptions::default() };
    assert!(matches!(Store::open_writer(directory.store(), &SCHEMA, invalid), Err(Error::InvalidInput { .. })));
    let invalid = OpenOptions { max_batch_size: 0, ..OpenOptions::default() };
    assert!(matches!(Store::open_writer(directory.store(), &SCHEMA, invalid), Err(Error::InvalidInput { .. })));
    let invalid = OpenOptions { batch_delay_ms: 10_000, ..OpenOptions::default() };
    assert!(matches!(Store::open_writer(directory.store(), &SCHEMA, invalid), Err(Error::InvalidInput { .. })));
}

#[test]
fn dropping_the_store_resolves_unsent_writes() {
    let directory = TempDir::new("drop");
    let store = open_migrated(&directory.store());
    let future = store.write(|_tx| Ok(()));
    drop(store);
    let outcome = block_on(future);
    assert!(matches!(outcome, Err(Error::Storage(apsa_db::StorageError::WriterStopped))));
}

#[test]
fn checks_counters_snapshot() {
    let directory = TempDir::new("counters");
    let store = open_migrated(&directory.store());
    block_on(store.flush()).expect("flush");
    let counters = store.counters();
    assert!(counters.batches >= 1);
    assert!(counters.open_read_snapshots == 0);
}

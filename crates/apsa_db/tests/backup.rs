mod support;

use apsa_db::{Error, OpenOptions, StorageError, Store, compact, count, get, verify};
use futures_lite::future::block_on;
use support::*;
use uuid::Uuid;

#[test]
fn backup_of_a_live_writer_is_readable() {
    let directory = TempDir::new("backup-live");
    let store = open_migrated(&directory.store());
    let id = Uuid::from_u128(1);
    block_on(
        store.write(move |tx| {
            apsa_db::insert::<User>(tx, &USERS, NewUser { id, email: "a@example.com".to_owned(), created: 0, team: None })
        }),
    )
    .expect("write");

    let destination = directory.path().join("copy.redb");
    match store.backup(&destination) {
        Ok(()) => {}
        Err(Error::Storage(StorageError::BackupUnsupported)) => return,
        Err(error) => panic!("backup failed: {error}"),
    }
    assert!(destination.exists());
    verify(&destination).expect("verify backup");
    let copy = Store::open_reader(&destination, &SCHEMA, OpenOptions::default()).expect("open backup");
    assert_eq!(copy.read(|tx| count(tx, &USERS)).expect("count"), 1);
    assert!(copy.read(|tx| get::<User>(tx, &USERS, &id)).expect("get").is_some());

    let again = store.backup(&destination);
    assert!(matches!(again, Err(Error::InvalidInput { .. })));
}

#[test]
fn compact_runs_offline() {
    let directory = TempDir::new("compact");
    let store = open_migrated(&directory.store());
    block_on(store.write(move |tx| {
        apsa_db::insert::<User>(tx, &USERS, NewUser { id: Uuid::from_u128(1), email: "a@example.com".to_owned(), created: 0, team: None })
    }))
    .expect("write");
    store.close().expect("close");
    drop(store);
    compact(directory.store()).expect("compact");
    verify(directory.store()).expect("verify");
    let store = Store::open_reader(directory.store(), &SCHEMA, OpenOptions::default()).expect("reopen");
    assert_eq!(store.read(|tx| count(tx, &USERS)).expect("count"), 1);
}

#[test]
fn verify_rejects_a_corrupt_file() {
    let directory = TempDir::new("corrupt");
    let path = directory.path().join("junk.redb");
    std::fs::write(&path, b"not a database").expect("write junk");
    assert!(verify(&path).is_err());
}

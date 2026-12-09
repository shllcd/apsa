#![expect(dead_code, reason = "shared fixture used by several test binaries")]
#![expect(clippy::expect_used, reason = "test fixture")]

use std::sync::atomic::{AtomicU64, Ordering};

use apsa_codec::{Decode, Encode};
use apsa_db::{
    BucketDescriptor, FieldDescriptor, FieldKind, IndexDescriptor, IndexEntry, IndexKeyDescriptor, JobDescriptor, JobError, KeyPart,
    Migration, MigrationTx, Migrator, OpenOptions, Priority, QueueDescriptor, ReferenceDescriptor, ReferenceEntry, SchemaDescriptor, Store,
    Table, TableDescriptor,
};
use uuid::Uuid;

pub const USERS: TableDescriptor = TableDescriptor {
    name: "users",
    primary_key: 1,
    fields: &[
        FieldDescriptor { id: 1, name: "id", kind: FieldKind::Uuid, is_optional: false, default: None },
        FieldDescriptor { id: 2, name: "email", kind: FieldKind::Str, is_optional: false, default: None },
        FieldDescriptor { id: 3, name: "created", kind: FieldKind::Time, is_optional: false, default: None },
        FieldDescriptor { id: 4, name: "team", kind: FieldKind::Uuid, is_optional: true, default: None },
    ],
    indexes: &[IndexDescriptor { name: "by_email", keys: &[IndexKeyDescriptor { field: 2, is_multi: false }], is_unique: true }],
    buckets: &[],
    references: &[],
};

pub const POSTS: TableDescriptor = TableDescriptor {
    name: "posts",
    primary_key: 1,
    fields: &[
        FieldDescriptor { id: 1, name: "id", kind: FieldKind::Uuid, is_optional: false, default: None },
        FieldDescriptor { id: 2, name: "author", kind: FieldKind::Uuid, is_optional: false, default: None },
        FieldDescriptor { id: 3, name: "title", kind: FieldKind::Str, is_optional: false, default: None },
        FieldDescriptor { id: 4, name: "score", kind: FieldKind::U32, is_optional: false, default: None },
        FieldDescriptor { id: 5, name: "tags", kind: FieldKind::Vec(&FieldKind::Str), is_optional: false, default: None },
        FieldDescriptor { id: 6, name: "updated", kind: FieldKind::Time, is_optional: false, default: None },
    ],
    indexes: &[
        IndexDescriptor { name: "by_title", keys: &[IndexKeyDescriptor { field: 3, is_multi: false }], is_unique: true },
        IndexDescriptor {
            name: "by_author",
            keys: &[IndexKeyDescriptor { field: 2, is_multi: false }, IndexKeyDescriptor { field: 4, is_multi: false }],
            is_unique: false,
        },
        IndexDescriptor { name: "by_tag", keys: &[IndexKeyDescriptor { field: 5, is_multi: true }], is_unique: false },
    ],
    buckets: &[BucketDescriptor { name: "body", key: 1, max_bytes: Some(1024) }],
    references: &[ReferenceDescriptor { field: 2, table: "users", key: "id", cascade: true }],
};

pub const PING: JobDescriptor = JobDescriptor {
    queue: "jobs",
    job: "Ping",
    ordinal: 1,
    priority: Priority::Normal,
    lease_ms: 50,
    max_retries: 2,
    backoff_ms: 5,
    max_backoff_ms: 20,
    dedup_field: Some(1),
};

pub const WORK: JobDescriptor = JobDescriptor {
    queue: "jobs",
    job: "Work",
    ordinal: 2,
    priority: Priority::High,
    lease_ms: 50,
    max_retries: 0,
    backoff_ms: 5,
    max_backoff_ms: 20,
    dedup_field: None,
};

pub const JOBS: QueueDescriptor = QueueDescriptor { name: "jobs", jobs: &[PING, WORK] };

pub const SCHEMA_V1: SchemaDescriptor =
    SchemaDescriptor { name: "test", format_version: apsa_db::STORE_FORMAT_VERSION, latest_migration: 1, tables: &[USERS], queues: &[] };

pub const SCHEMA: SchemaDescriptor = SchemaDescriptor {
    name: "test",
    format_version: apsa_db::STORE_FORMAT_VERSION,
    latest_migration: 2,
    tables: &[USERS, POSTS],
    queues: &[JOBS],
};

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub created: u64,
    pub team: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewUser {
    pub id: Uuid,
    pub email: String,
    pub created: u64,
    pub team: Option<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserPatch {
    pub email: Option<String>,
    pub team: Option<Option<Uuid>>,
}

impl Table for User {
    type NewRow = NewUser;
    type Patch = UserPatch;
    type Key = Uuid;

    const DESCRIPTOR: TableDescriptor = USERS;

    fn key(&self) -> Self::Key {
        self.id
    }

    fn from_new(row: Self::NewRow) -> Self {
        Self { id: row.id, email: row.email, created: row.created, team: row.team }
    }

    fn apply_patch(&mut self, patch: Self::Patch) -> apsa_db::Result<()> {
        if let Some(email) = patch.email {
            self.email = email;
        }
        if let Some(team) = patch.team {
            self.team = team;
        }
        Ok(())
    }

    fn index_entries(&self) -> apsa_db::Result<Vec<IndexEntry>> {
        Ok(Vec::new())
    }

    fn reference_entries(&self) -> apsa_db::Result<Vec<ReferenceEntry>> {
        Ok(Vec::new())
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct Post {
    pub id: Uuid,
    pub author: Uuid,
    pub title: String,
    pub score: u32,
    pub tags: Vec<String>,
    pub updated: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewPost {
    pub id: Uuid,
    pub author: Uuid,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PostPatch {
    pub title: Option<String>,
    pub score: Option<u32>,
    pub tags: Option<Vec<String>>,
}

impl Table for Post {
    type NewRow = NewPost;
    type Patch = PostPatch;
    type Key = Uuid;

    const DESCRIPTOR: TableDescriptor = POSTS;

    fn key(&self) -> Self::Key {
        self.id
    }

    fn from_new(row: Self::NewRow) -> Self {
        Self { id: row.id, author: row.author, title: row.title, score: 0, tags: Vec::new(), updated: 0 }
    }

    fn apply_patch(&mut self, patch: Self::Patch) -> apsa_db::Result<()> {
        if let Some(title) = patch.title {
            self.title = title;
        }
        if let Some(score) = patch.score {
            self.score = score;
        }
        if let Some(tags) = patch.tags {
            self.tags = tags;
        }
        Ok(())
    }

    fn index_entries(&self) -> apsa_db::Result<Vec<IndexEntry>> {
        Ok(Vec::new())
    }

    fn reference_entries(&self) -> apsa_db::Result<Vec<ReferenceEntry>> {
        Ok(Vec::new())
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct Ping {
    pub user_id: Uuid,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct Work {
    pub value: u32,
}

impl apsa_db::Job for Ping {
    const DESCRIPTOR: JobDescriptor = PING;

    fn dedup_key(&self) -> Option<Vec<u8>> {
        Some(self.user_id.as_bytes().to_vec())
    }
}

impl apsa_db::Job for Work {
    const DESCRIPTOR: JobDescriptor = WORK;

    fn dedup_key(&self) -> Option<Vec<u8>> {
        None
    }
}

pub struct RetryWorker;

impl apsa_db::QueueWorker for RetryWorker {
    fn dispatch(
        &self,
        _cx: apsa_db::JobCx,
        ordinal: u16,
        payload: apsa_db::QueuePayload,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = apsa_db::JobResult> + Send + '_>> {
        Box::pin(async move {
            match ordinal {
                1 => {
                    let job: Ping = apsa_codec::from_slice(&payload).map_err(|error| JobError::Fatal { reason: error.to_string() })?;
                    match job.note.as_str() {
                        "retry" => Err(JobError::Retry { reason: "retry requested".to_owned() }),
                        "retry-after" => Err(JobError::RetryAfter { delay_ms: 1, reason: "later".to_owned() }),
                        "fatal" => Err(JobError::Fatal { reason: "fatal requested".to_owned() }),
                        _ => Ok(()),
                    }
                }
                2 => {
                    let _: Work = apsa_codec::from_slice(&payload).map_err(|error| JobError::Fatal { reason: error.to_string() })?;
                    Ok(())
                }
                other => Err(JobError::Fatal { reason: format!("unknown ordinal {other}") }),
            }
        })
    }
}

pub struct Counter;

impl KeyPart for Counter {
    fn encode_key(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(b"fixed");
    }
}

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: std::path::PathBuf,
}

impl TempDir {
    pub fn new(name: &str) -> Self {
        let unique = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("apsa-db-{}-{unique}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp dir");
        Self { path }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn store(&self) -> std::path::PathBuf {
        self.path.join("store.redb")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct CreateUsers;

impl Migration for CreateUsers {
    fn version(&self) -> u64 {
        1
    }

    fn name(&self) -> &'static str {
        "create_users"
    }

    fn up(&self, tx: &mut MigrationTx<'_>) -> apsa_db::Result<()> {
        tx.create_table("users")
    }
}

struct CreatePosts;

impl Migration for CreatePosts {
    fn version(&self) -> u64 {
        2
    }

    fn name(&self) -> &'static str {
        "create_posts"
    }

    fn up(&self, tx: &mut MigrationTx<'_>) -> apsa_db::Result<()> {
        tx.create_table("posts")?;
        tx.create_queue("jobs")
    }
}

#[must_use]
pub fn migrated_migrator() -> Migrator {
    Migrator::new(vec![Box::new(CreateUsers), Box::new(CreatePosts)])
}

pub fn open(store_path: &std::path::Path) -> Store {
    Store::open_writer(store_path, &SCHEMA, OpenOptions::default()).expect("open writer")
}

pub fn open_migrated(store_path: &std::path::Path) -> Store {
    let store = open(store_path);
    let applied = futures_lite::future::block_on(migrated_migrator().up(&store)).expect("migrate");
    assert_eq!(applied, vec![1, 2]);
    store
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_millis() as u64).unwrap_or(0)
}

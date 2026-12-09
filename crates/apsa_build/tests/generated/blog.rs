#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PostState {
    Draft,
    Published,
    Archived,
    Unknown(u8),
}

impl crate::apsa::codec::Encode for PostState {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {
        match self {
            Self::Draft => w.tag(0u32, false),
            Self::Published => w.tag(1u32, false),
            Self::Archived => w.tag(2u32, false),
            Self::Unknown(value) => w.tag(u32::from(*value), false),
        }
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        match self {
            Self::Draft => ::core::option::Option::Some(1),
            Self::Published => ::core::option::Option::Some(1),
            Self::Archived => ::core::option::Option::Some(1),
            Self::Unknown(value) => ::core::option::Option::Some((64 - (u64::from(*value) << 1 | 1).leading_zeros() as usize).div_ceil(7)),
        }
    }
}

impl<'de> crate::apsa::codec::Decode<'de> for PostState {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {
        match r.tag()? {
            (0u32, false) => ::core::result::Result::Ok(Self::Draft),
            (0u32, true) => ::core::result::Result::Err(crate::apsa::codec::Error::UnexpectedPayload { ty: "PostState", index: 0u32 }),
            (1u32, false) => ::core::result::Result::Ok(Self::Published),
            (1u32, true) => ::core::result::Result::Err(crate::apsa::codec::Error::UnexpectedPayload { ty: "PostState", index: 1u32 }),
            (2u32, false) => ::core::result::Result::Ok(Self::Archived),
            (2u32, true) => ::core::result::Result::Err(crate::apsa::codec::Error::UnexpectedPayload { ty: "PostState", index: 2u32 }),
            (index, has_payload) => {
                if has_payload { r.skip_frame()?; }
                ::core::convert::TryFrom::try_from(index).map(Self::Unknown).map_err(|_| crate::apsa::codec::Error::UnknownVariant { ty: "PostState", index })
            }
        }
    }
}



pub mod db {
    pub fn open(path: impl ::std::convert::AsRef<::std::path::Path>) -> crate::apsa::db::Result<crate::apsa::db::Store> {
        crate::apsa::db::Store::open_writer(path, &SCHEMA, ::core::default::Default::default())
    }

    pub fn open_with(path: impl ::std::convert::AsRef<::std::path::Path>, options: crate::apsa::db::OpenOptions) -> crate::apsa::db::Result<crate::apsa::db::Store> {
        crate::apsa::db::Store::open_writer(path, &SCHEMA, options)
    }

    pub fn open_reader(path: impl ::std::convert::AsRef<::std::path::Path>) -> crate::apsa::db::Result<crate::apsa::db::Store> {
        crate::apsa::db::Store::open_reader(path, &SCHEMA, ::core::default::Default::default())
    }

    pub fn open_reader_with(path: impl ::std::convert::AsRef<::std::path::Path>, options: crate::apsa::db::OpenOptions) -> crate::apsa::db::Result<crate::apsa::db::Store> {
        crate::apsa::db::Store::open_reader(path, &SCHEMA, options)
    }

    pub fn migrator() -> crate::apsa::db::Migrator {
        crate::migrations::migrator()
    }

    pub const SCHEMA: crate::apsa::db::SchemaDescriptor = crate::apsa::db::SchemaDescriptor {
        name: "blog",
        format_version: crate::apsa::db::STORE_FORMAT_VERSION,
        latest_migration: 0,
        tables: &[
            users::TABLE,
            posts::TABLE,
        ],
        queues: &[
            jobs::QUEUE,
        ],
    };

    impl crate::apsa::db::KeyPart for super::PostState {
        fn encode_key(&self, out: &mut ::std::vec::Vec<u8>) {
            let value: u32 = match self {
                Self::Draft => 0,
                Self::Published => 1,
                Self::Archived => 2,
                Self::Unknown(value) => u32::from(*value),
            };
            out.extend_from_slice(&value.to_be_bytes());
        }
    }

    pub mod users {
        pub const TABLE: crate::apsa::db::TableDescriptor = crate::apsa::db::TableDescriptor {
            name: "users",
            primary_key: 1,
            fields: &[
                crate::apsa::db::FieldDescriptor { id: 1, name: "id", kind: crate::apsa::db::FieldKind::Uuid, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 2, name: "email", kind: crate::apsa::db::FieldKind::Str, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 3, name: "created", kind: crate::apsa::db::FieldKind::Time, is_optional: false, default: ::core::option::Option::None },
            ],
            indexes: INDEXES,
            buckets: BUCKETS,
            references: REFERENCES,
        };

        pub const INDEXES: &[crate::apsa::db::IndexDescriptor] = &[
        ];

        pub const BUCKETS: &[crate::apsa::db::BucketDescriptor] = &[
        ];

        pub const REFERENCES: &[crate::apsa::db::ReferenceDescriptor] = &[
        ];

        #[derive(Debug, Clone, PartialEq)]
        pub struct Row {
            pub id: crate::apsa::Uuid,
            pub email: ::std::string::String,
            pub created: crate::apsa::Timestamp,
        }

        impl crate::apsa::codec::Encode for Row {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(0u64, |w| {
                    crate::apsa::codec::Encode::encode(&self.id, w);
                    crate::apsa::codec::Encode::encode(&self.email, w);
                    crate::apsa::codec::Encode::encode(&self.created, w);
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = 0u64;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.id)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.email)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.created)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for Row {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, _) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    id: crate::apsa::codec::Decode::decode(r)?,
                    email: crate::apsa::codec::Decode::decode(r)?,
                    created: crate::apsa::codec::Decode::decode(r)?,
                })
            }
        }


        #[derive(Debug, Clone, PartialEq)]
        pub struct NewRow {
            pub id: crate::apsa::Uuid,
            pub email: ::std::string::String,
            pub created: crate::apsa::Timestamp,
        }

        impl crate::apsa::codec::Encode for NewRow {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(0u64, |w| {
                    crate::apsa::codec::Encode::encode(&self.id, w);
                    crate::apsa::codec::Encode::encode(&self.email, w);
                    crate::apsa::codec::Encode::encode(&self.created, w);
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = 0u64;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.id)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.email)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.created)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for NewRow {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, _) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    id: crate::apsa::codec::Decode::decode(r)?,
                    email: crate::apsa::codec::Decode::decode(r)?,
                    created: crate::apsa::codec::Decode::decode(r)?,
                })
            }
        }


        #[derive(Debug, Clone, PartialEq, Default)]
        pub struct Patch {
            pub email: ::core::option::Option<::std::string::String>,
            pub created: ::core::option::Option<crate::apsa::Timestamp>,
        }

        impl crate::apsa::codec::Encode for Patch {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(u64::from(self.email.is_some()) | u64::from(self.created.is_some()) << 1, |w| {
                    if let ::core::option::Option::Some(value) = &self.email {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.created {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = u64::from(self.email.is_some()) | u64::from(self.created.is_some()) << 1;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                if let ::core::option::Option::Some(value) = &self.email {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.created {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for Patch {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, mask) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    email: if mask & (1u64 << 0) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    created: if mask & (1u64 << 1) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                })
            }
        }


        impl crate::apsa::db::Table for Row {
            type NewRow = NewRow;
            type Patch = Patch;
            type Key = crate::apsa::Uuid;

            const DESCRIPTOR: crate::apsa::db::TableDescriptor = TABLE;

            fn key(&self) -> Self::Key {
                self.id
            }

            fn from_new(row: NewRow) -> Self {
                Self {
                    id: row.id,
                    email: row.email,
                    created: row.created,
                }
            }

            fn apply_patch(&mut self, patch: Patch) -> crate::apsa::db::Result<()> {
                if let ::core::option::Option::Some(value) = patch.email {
                    self.email = value;
                }
                if let ::core::option::Option::Some(value) = patch.created {
                    self.created = value;
                }
                ::core::result::Result::Ok(())
            }

            fn index_entries(&self) -> crate::apsa::db::Result<::std::vec::Vec<crate::apsa::db::IndexEntry>> {
                crate::apsa::db::index_entries(self, &TABLE)
            }

            fn reference_entries(&self) -> crate::apsa::db::Result<::std::vec::Vec<crate::apsa::db::ReferenceEntry>> {
                crate::apsa::db::reference_entries(self, &TABLE)
            }
        }

        pub fn get(reader: &impl crate::apsa::db::Reader, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<::core::option::Option<Row>> {
            crate::apsa::db::get(reader, &TABLE, key)
        }

        pub fn exists(reader: &impl crate::apsa::db::Reader, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<bool> {
            crate::apsa::db::exists(reader, &TABLE, key)
        }

        pub fn count(reader: &impl crate::apsa::db::Reader) -> crate::apsa::db::Result<u64> {
            crate::apsa::db::count(reader, &TABLE)
        }

        pub fn all(reader: &impl crate::apsa::db::Reader) -> crate::apsa::db::Result<crate::apsa::db::Cursor<'_, Row>> {
            crate::apsa::db::all(reader, &TABLE)
        }

        pub fn insert(tx: &mut crate::apsa::db::WriteTx<'_>, row: NewRow) -> crate::apsa::db::Result<Row> {
            crate::apsa::db::insert(tx, &TABLE, row)
        }

        pub fn upsert(tx: &mut crate::apsa::db::WriteTx<'_>, row: &Row) -> crate::apsa::db::Result<()> {
            crate::apsa::db::upsert(tx, &TABLE, row)
        }

        pub fn patch(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid, patch: Patch) -> crate::apsa::db::Result<Row> {
            crate::apsa::db::patch(tx, &TABLE, key, patch)
        }

        pub fn delete(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<crate::apsa::db::Deleted> {
            crate::apsa::db::delete(tx, &TABLE, key)
        }
    }

    pub mod posts {
        pub const TABLE: crate::apsa::db::TableDescriptor = crate::apsa::db::TableDescriptor {
            name: "posts",
            primary_key: 1,
            fields: &[
                crate::apsa::db::FieldDescriptor { id: 1, name: "id", kind: crate::apsa::db::FieldKind::Uuid, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 2, name: "author", kind: crate::apsa::db::FieldKind::Uuid, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 3, name: "slug", kind: crate::apsa::db::FieldKind::Str, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 4, name: "title", kind: crate::apsa::db::FieldKind::Str, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 5, name: "state", kind: crate::apsa::db::FieldKind::Enum, is_optional: false, default: ::core::option::Option::Some(&[0]) },
                crate::apsa::db::FieldDescriptor { id: 6, name: "created", kind: crate::apsa::db::FieldKind::Time, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 7, name: "changed", kind: crate::apsa::db::FieldKind::Time, is_optional: false, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 8, name: "cover", kind: crate::apsa::db::FieldKind::Bytes, is_optional: true, default: ::core::option::Option::None },
                crate::apsa::db::FieldDescriptor { id: 9, name: "tags", kind: crate::apsa::db::FieldKind::Vec(&crate::apsa::db::FieldKind::Str), is_optional: false, default: ::core::option::Option::None },
            ],
            indexes: INDEXES,
            buckets: BUCKETS,
            references: REFERENCES,
        };

        pub const INDEXES: &[crate::apsa::db::IndexDescriptor] = &[
            crate::apsa::db::IndexDescriptor {
                name: "by_slug",
                keys: &[
                    crate::apsa::db::IndexKeyDescriptor { field: 3, is_multi: false },
                ],
                is_unique: true,
            },
            crate::apsa::db::IndexDescriptor {
                name: "by_author",
                keys: &[
                    crate::apsa::db::IndexKeyDescriptor { field: 2, is_multi: false },
                    crate::apsa::db::IndexKeyDescriptor { field: 6, is_multi: false },
                ],
                is_unique: false,
            },
            crate::apsa::db::IndexDescriptor {
                name: "by_feed",
                keys: &[
                    crate::apsa::db::IndexKeyDescriptor { field: 5, is_multi: false },
                    crate::apsa::db::IndexKeyDescriptor { field: 7, is_multi: false },
                ],
                is_unique: false,
            },
            crate::apsa::db::IndexDescriptor {
                name: "by_tag",
                keys: &[
                    crate::apsa::db::IndexKeyDescriptor { field: 9, is_multi: true },
                    crate::apsa::db::IndexKeyDescriptor { field: 7, is_multi: false },
                ],
                is_unique: false,
            },
        ];

        pub const BUCKETS: &[crate::apsa::db::BucketDescriptor] = &[
            crate::apsa::db::BucketDescriptor { name: "body", key: 1, max_bytes: ::core::option::Option::Some(4194304) },
            crate::apsa::db::BucketDescriptor { name: "preview", key: 1, max_bytes: ::core::option::Option::Some(524288) },
        ];

        pub const REFERENCES: &[crate::apsa::db::ReferenceDescriptor] = &[
            crate::apsa::db::ReferenceDescriptor { field: 2, table: "users", key: "id", cascade: true },
        ];

        #[derive(Debug, Clone, PartialEq)]
        pub struct Row {
            pub id: crate::apsa::Uuid,
            pub author: crate::apsa::Uuid,
            pub slug: ::std::string::String,
            pub title: ::std::string::String,
            pub state: super::super::PostState,
            pub created: crate::apsa::Timestamp,
            pub changed: crate::apsa::Timestamp,
            pub cover: ::core::option::Option<crate::apsa::Bytes>,
            pub tags: ::std::vec::Vec<::std::string::String>,
        }

        impl crate::apsa::codec::Encode for Row {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(u64::from(self.cover.is_some()), |w| {
                    crate::apsa::codec::Encode::encode(&self.id, w);
                    crate::apsa::codec::Encode::encode(&self.author, w);
                    crate::apsa::codec::Encode::encode(&self.slug, w);
                    crate::apsa::codec::Encode::encode(&self.title, w);
                    crate::apsa::codec::Encode::encode(&self.state, w);
                    crate::apsa::codec::Encode::encode(&self.created, w);
                    crate::apsa::codec::Encode::encode(&self.changed, w);
                    if let ::core::option::Option::Some(value) = &self.cover {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    crate::apsa::codec::Encode::encode(&self.tags, w);
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = u64::from(self.cover.is_some());
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.id)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.author)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.slug)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.title)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.state)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.created)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.changed)?)?;
                if let ::core::option::Option::Some(value) = &self.cover {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.tags)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for Row {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, mask) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    id: crate::apsa::codec::Decode::decode(r)?,
                    author: crate::apsa::codec::Decode::decode(r)?,
                    slug: crate::apsa::codec::Decode::decode(r)?,
                    title: crate::apsa::codec::Decode::decode(r)?,
                    state: if r.is_empty() { super::super::PostState::Draft } else { crate::apsa::codec::Decode::decode(r)? },
                    created: crate::apsa::codec::Decode::decode(r)?,
                    changed: crate::apsa::codec::Decode::decode(r)?,
                    cover: if mask & (1u64 << 0) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    tags: crate::apsa::codec::Decode::decode(r)?,
                })
            }
        }


        #[derive(Debug, Clone, PartialEq)]
        pub struct NewRow {
            pub id: crate::apsa::Uuid,
            pub author: crate::apsa::Uuid,
            pub slug: ::std::string::String,
            pub title: ::std::string::String,
            pub created: crate::apsa::Timestamp,
            pub changed: crate::apsa::Timestamp,
        }

        impl crate::apsa::codec::Encode for NewRow {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(0u64, |w| {
                    crate::apsa::codec::Encode::encode(&self.id, w);
                    crate::apsa::codec::Encode::encode(&self.author, w);
                    crate::apsa::codec::Encode::encode(&self.slug, w);
                    crate::apsa::codec::Encode::encode(&self.title, w);
                    crate::apsa::codec::Encode::encode(&self.created, w);
                    crate::apsa::codec::Encode::encode(&self.changed, w);
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = 0u64;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.id)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.author)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.slug)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.title)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.created)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.changed)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for NewRow {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, _) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    id: crate::apsa::codec::Decode::decode(r)?,
                    author: crate::apsa::codec::Decode::decode(r)?,
                    slug: crate::apsa::codec::Decode::decode(r)?,
                    title: crate::apsa::codec::Decode::decode(r)?,
                    created: crate::apsa::codec::Decode::decode(r)?,
                    changed: crate::apsa::codec::Decode::decode(r)?,
                })
            }
        }


        #[derive(Debug, Clone, PartialEq, Default)]
        pub struct Patch {
            pub author: ::core::option::Option<crate::apsa::Uuid>,
            pub slug: ::core::option::Option<::std::string::String>,
            pub title: ::core::option::Option<::std::string::String>,
            pub state: ::core::option::Option<super::super::PostState>,
            pub created: ::core::option::Option<crate::apsa::Timestamp>,
            pub changed: ::core::option::Option<crate::apsa::Timestamp>,
            pub cover: ::core::option::Option<::core::option::Option<crate::apsa::Bytes>>,
            pub tags: ::core::option::Option<::std::vec::Vec<::std::string::String>>,
        }

        impl crate::apsa::codec::Encode for Patch {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(u64::from(self.author.is_some()) | u64::from(self.slug.is_some()) << 1 | u64::from(self.title.is_some()) << 2 | u64::from(self.state.is_some()) << 3 | u64::from(self.created.is_some()) << 4 | u64::from(self.changed.is_some()) << 5 | u64::from(self.cover.is_some()) << 6 | u64::from(self.tags.is_some()) << 7, |w| {
                    if let ::core::option::Option::Some(value) = &self.author {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.slug {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.title {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.state {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.created {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.changed {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.cover {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                    if let ::core::option::Option::Some(value) = &self.tags {
                        crate::apsa::codec::Encode::encode(value, w);
                    }
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = u64::from(self.author.is_some()) | u64::from(self.slug.is_some()) << 1 | u64::from(self.title.is_some()) << 2 | u64::from(self.state.is_some()) << 3 | u64::from(self.created.is_some()) << 4 | u64::from(self.changed.is_some()) << 5 | u64::from(self.cover.is_some()) << 6 | u64::from(self.tags.is_some()) << 7;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                if let ::core::option::Option::Some(value) = &self.author {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.slug {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.title {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.state {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.created {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.changed {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.cover {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                if let ::core::option::Option::Some(value) = &self.tags {
                    size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
                }
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for Patch {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, mask) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    author: if mask & (1u64 << 0) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    slug: if mask & (1u64 << 1) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    title: if mask & (1u64 << 2) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    state: if mask & (1u64 << 3) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    created: if mask & (1u64 << 4) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    changed: if mask & (1u64 << 5) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    cover: if mask & (1u64 << 6) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                    tags: if mask & (1u64 << 7) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
                })
            }
        }


        impl crate::apsa::db::Table for Row {
            type NewRow = NewRow;
            type Patch = Patch;
            type Key = crate::apsa::Uuid;

            const DESCRIPTOR: crate::apsa::db::TableDescriptor = TABLE;

            fn key(&self) -> Self::Key {
                self.id
            }

            fn from_new(row: NewRow) -> Self {
                Self {
                    id: row.id,
                    author: row.author,
                    slug: row.slug,
                    title: row.title,
                    state: super::super::PostState::Draft,
                    created: row.created,
                    changed: row.changed,
                    cover: ::core::option::Option::None,
                    tags: ::core::default::Default::default(),
                }
            }

            fn apply_patch(&mut self, patch: Patch) -> crate::apsa::db::Result<()> {
                if let ::core::option::Option::Some(value) = patch.author {
                    self.author = value;
                }
                if let ::core::option::Option::Some(value) = patch.slug {
                    self.slug = value;
                }
                if let ::core::option::Option::Some(value) = patch.title {
                    self.title = value;
                }
                if let ::core::option::Option::Some(value) = patch.state {
                    self.state = value;
                }
                if let ::core::option::Option::Some(value) = patch.created {
                    self.created = value;
                }
                if let ::core::option::Option::Some(value) = patch.changed {
                    self.changed = value;
                }
                if let ::core::option::Option::Some(value) = patch.cover {
                    self.cover = value;
                }
                if let ::core::option::Option::Some(value) = patch.tags {
                    self.tags = value;
                }
                ::core::result::Result::Ok(())
            }

            fn index_entries(&self) -> crate::apsa::db::Result<::std::vec::Vec<crate::apsa::db::IndexEntry>> {
                crate::apsa::db::index_entries(self, &TABLE)
            }

            fn reference_entries(&self) -> crate::apsa::db::Result<::std::vec::Vec<crate::apsa::db::ReferenceEntry>> {
                crate::apsa::db::reference_entries(self, &TABLE)
            }
        }

        pub fn get(reader: &impl crate::apsa::db::Reader, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<::core::option::Option<Row>> {
            crate::apsa::db::get(reader, &TABLE, key)
        }

        pub fn exists(reader: &impl crate::apsa::db::Reader, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<bool> {
            crate::apsa::db::exists(reader, &TABLE, key)
        }

        pub fn count(reader: &impl crate::apsa::db::Reader) -> crate::apsa::db::Result<u64> {
            crate::apsa::db::count(reader, &TABLE)
        }

        pub fn all(reader: &impl crate::apsa::db::Reader) -> crate::apsa::db::Result<crate::apsa::db::Cursor<'_, Row>> {
            crate::apsa::db::all(reader, &TABLE)
        }

        pub fn insert(tx: &mut crate::apsa::db::WriteTx<'_>, row: NewRow) -> crate::apsa::db::Result<Row> {
            crate::apsa::db::insert(tx, &TABLE, row)
        }

        pub fn upsert(tx: &mut crate::apsa::db::WriteTx<'_>, row: &Row) -> crate::apsa::db::Result<()> {
            crate::apsa::db::upsert(tx, &TABLE, row)
        }

        pub fn patch(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid, patch: Patch) -> crate::apsa::db::Result<Row> {
            crate::apsa::db::patch(tx, &TABLE, key, patch)
        }

        pub fn delete(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<crate::apsa::db::Deleted> {
            crate::apsa::db::delete(tx, &TABLE, key)
        }

        pub fn by_slug(reader: &impl crate::apsa::db::Reader, slug: &str) -> crate::apsa::db::Result<::core::option::Option<Row>> {
            crate::apsa::db::find_one(reader, &TABLE, &INDEXES[0], &(slug, ))
        }

        pub fn by_author<'a>(reader: &'a impl crate::apsa::db::Reader, author: &crate::apsa::Uuid) -> crate::apsa::db::Result<crate::apsa::db::Cursor<'a, Row>> {
            crate::apsa::db::find(reader, &TABLE, &INDEXES[1], &(author, ))
        }

        pub fn by_feed<'a>(reader: &'a impl crate::apsa::db::Reader, state: &super::super::PostState) -> crate::apsa::db::Result<crate::apsa::db::Cursor<'a, Row>> {
            crate::apsa::db::find(reader, &TABLE, &INDEXES[2], &(state, ))
        }

        pub fn by_tag<'a>(reader: &'a impl crate::apsa::db::Reader, tags: &str) -> crate::apsa::db::Result<crate::apsa::db::Cursor<'a, Row>> {
            crate::apsa::db::find(reader, &TABLE, &INDEXES[3], &(tags, ))
        }

        pub mod body {
            pub const BUCKET: crate::apsa::db::BucketDescriptor = crate::apsa::db::BucketDescriptor { name: "body", key: 1, max_bytes: ::core::option::Option::Some(4194304) };

            pub fn get(reader: &impl crate::apsa::db::Reader, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<::core::option::Option<::std::vec::Vec<u8>>> {
                crate::apsa::db::bucket_get(reader, &super::TABLE, &BUCKET, key)
            }

            pub fn put(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid, bytes: &[u8]) -> crate::apsa::db::Result<()> {
                crate::apsa::db::bucket_put(tx, &super::TABLE, &BUCKET, key, bytes)
            }

            pub fn delete(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<bool> {
                crate::apsa::db::bucket_delete(tx, &super::TABLE, &BUCKET, key)
            }

            pub fn count(reader: &impl crate::apsa::db::Reader) -> crate::apsa::db::Result<u64> {
                crate::apsa::db::bucket_count(reader, &super::TABLE, &BUCKET)
            }
        }

        pub mod preview {
            pub const BUCKET: crate::apsa::db::BucketDescriptor = crate::apsa::db::BucketDescriptor { name: "preview", key: 1, max_bytes: ::core::option::Option::Some(524288) };

            pub fn get(reader: &impl crate::apsa::db::Reader, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<::core::option::Option<::std::vec::Vec<u8>>> {
                crate::apsa::db::bucket_get(reader, &super::TABLE, &BUCKET, key)
            }

            pub fn put(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid, bytes: &[u8]) -> crate::apsa::db::Result<()> {
                crate::apsa::db::bucket_put(tx, &super::TABLE, &BUCKET, key, bytes)
            }

            pub fn delete(tx: &mut crate::apsa::db::WriteTx<'_>, key: &crate::apsa::Uuid) -> crate::apsa::db::Result<bool> {
                crate::apsa::db::bucket_delete(tx, &super::TABLE, &BUCKET, key)
            }

            pub fn count(reader: &impl crate::apsa::db::Reader) -> crate::apsa::db::Result<u64> {
                crate::apsa::db::bucket_count(reader, &super::TABLE, &BUCKET)
            }
        }
    }

    pub mod jobs {
        pub const SEND_WELCOME: crate::apsa::db::JobDescriptor = crate::apsa::db::JobDescriptor { queue: "Jobs", job: "SendWelcome", ordinal: 1, priority: crate::apsa::db::Priority::Normal, lease_ms: 60000, max_retries: 5, backoff_ms: 1_000, max_backoff_ms: 3_600_000, dedup_field: ::core::option::Option::Some(1) };

        pub const MAKE_THUMBNAIL: crate::apsa::db::JobDescriptor = crate::apsa::db::JobDescriptor { queue: "Jobs", job: "MakeThumbnail", ordinal: 2, priority: crate::apsa::db::Priority::Normal, lease_ms: 300000, max_retries: 3, backoff_ms: 1_000, max_backoff_ms: 3_600_000, dedup_field: ::core::option::Option::Some(1) };

        pub const QUEUE: crate::apsa::db::QueueDescriptor = crate::apsa::db::QueueDescriptor {
            name: "Jobs",
            jobs: &[
                SEND_WELCOME,
                MAKE_THUMBNAIL,
            ],
        };

        #[derive(Debug, Clone, PartialEq)]
        pub struct SendWelcome {
            pub user_id: crate::apsa::Uuid,
            pub email: ::std::string::String,
        }

        impl crate::apsa::codec::Encode for SendWelcome {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(0u64, |w| {
                    crate::apsa::codec::Encode::encode(&self.user_id, w);
                    crate::apsa::codec::Encode::encode(&self.email, w);
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = 0u64;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.user_id)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.email)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for SendWelcome {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, _) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    user_id: crate::apsa::codec::Decode::decode(r)?,
                    email: crate::apsa::codec::Decode::decode(r)?,
                })
            }
        }


        impl crate::apsa::db::Job for SendWelcome {
            const DESCRIPTOR: crate::apsa::db::JobDescriptor = SEND_WELCOME;

            fn dedup_key(&self) -> ::core::option::Option<::std::vec::Vec<u8>> {
                ::core::option::Option::Some(crate::apsa::codec::to_vec(&self.user_id))
            }
        }

        #[derive(Debug, Clone, PartialEq)]
        pub struct MakeThumbnail {
            pub post_id: crate::apsa::Uuid,
            pub width: u16,
        }

        impl crate::apsa::codec::Encode for MakeThumbnail {
            fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

                w.frame(0u64, |w| {
                    crate::apsa::codec::Encode::encode(&self.post_id, w);
                    crate::apsa::codec::Encode::encode(&self.width, w);
                });
            }

            fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
                let mut size = 0usize;
                let mask = 0u64;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.post_id)?)?;
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.width)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
            }
        }

        impl<'de> crate::apsa::codec::Decode<'de> for MakeThumbnail {
            fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

                let (mut body, _) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self {
                    post_id: crate::apsa::codec::Decode::decode(r)?,
                    width: crate::apsa::codec::Decode::decode(r)?,
                })
            }
        }


        impl crate::apsa::db::Job for MakeThumbnail {
            const DESCRIPTOR: crate::apsa::db::JobDescriptor = MAKE_THUMBNAIL;

            fn dedup_key(&self) -> ::core::option::Option<::std::vec::Vec<u8>> {
                ::core::option::Option::Some(crate::apsa::codec::to_vec(&self.post_id))
            }
        }

        pub fn send_welcome(tx: &mut crate::apsa::db::WriteTx<'_>, job: SendWelcome) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push(tx, job)
        }

        pub fn send_welcome_with(tx: &mut crate::apsa::db::WriteTx<'_>, job: SendWelcome, options: crate::apsa::db::PushOptions) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push_with(tx, job, options)
        }

        pub fn make_thumbnail(tx: &mut crate::apsa::db::WriteTx<'_>, job: MakeThumbnail) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push(tx, job)
        }

        pub fn make_thumbnail_with(tx: &mut crate::apsa::db::WriteTx<'_>, job: MakeThumbnail, options: crate::apsa::db::PushOptions) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push_with(tx, job, options)
        }

        pub fn health(reader: &impl crate::apsa::db::Reader) -> crate::apsa::db::Result<crate::apsa::db::QueueHealth> {
            crate::apsa::db::queue_health(reader, "Jobs")
        }

        pub trait JobsWorker: ::core::marker::Send + ::core::marker::Sync + 'static {
            fn send_welcome(&self, cx: &crate::apsa::db::JobCx, job: SendWelcome) -> impl ::core::future::Future<Output = crate::apsa::db::JobResult> + ::core::marker::Send;
            fn make_thumbnail(&self, cx: &crate::apsa::db::JobCx, job: MakeThumbnail) -> impl ::core::future::Future<Output = crate::apsa::db::JobResult> + ::core::marker::Send;
        }

        pub struct JobsRunner<W> {
            worker: W,
            concurrency: usize,
            poll_interval_ms: u64,
        }

        impl<W: JobsWorker> JobsRunner<W> {
            pub fn new(worker: W) -> Self {
                Self { worker, concurrency: 1, poll_interval_ms: 1_000 }
            }

            pub fn concurrency(mut self, max_concurrent: usize) -> Self {
                self.concurrency = max_concurrent;
                self
            }

            pub fn poll_interval_ms(mut self, interval_ms: u64) -> Self {
                self.poll_interval_ms = interval_ms;
                self
            }
        }

        impl<W: JobsWorker> crate::apsa::db::Worker for JobsRunner<W> {
            fn run(self, store: crate::apsa::db::Store, executor: ::std::sync::Arc<crate::apsa::db::Executor<'static>>, shutdown: crate::apsa::db::Shutdown) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = ()> + ::core::marker::Send>> {
                let dispatch = Dispatch { worker: self.worker };
                let runner = crate::apsa::db::QueueRunner::new(&QUEUE, dispatch).concurrency(self.concurrency).poll_interval_ms(self.poll_interval_ms);
                ::std::boxed::Box::pin(crate::apsa::db::Worker::run(runner, store, executor, shutdown))
            }
        }

        struct Dispatch<W> {
            worker: W,
        }

        impl<W: JobsWorker> crate::apsa::db::QueueWorker for Dispatch<W> {
            fn dispatch(&self, cx: crate::apsa::db::JobCx, ordinal: u16, payload: crate::apsa::db::QueuePayload) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = crate::apsa::db::JobResult> + ::core::marker::Send + '_>> {
                ::std::boxed::Box::pin(async move {
                    match ordinal {
                        1u16 => {
                            let job: SendWelcome = match crate::apsa::codec::from_slice(&payload) {
                                ::core::result::Result::Ok(job) => job,
                                ::core::result::Result::Err(error) => {
                                    return ::core::result::Result::Err(crate::apsa::db::JobError::Fatal { reason: ::std::string::ToString::to_string(&error) });
                                }
                            };
                            self.worker.send_welcome(&cx, job).await
                        }
                        2u16 => {
                            let job: MakeThumbnail = match crate::apsa::codec::from_slice(&payload) {
                                ::core::result::Result::Ok(job) => job,
                                ::core::result::Result::Err(error) => {
                                    return ::core::result::Result::Err(crate::apsa::db::JobError::Fatal { reason: ::std::string::ToString::to_string(&error) });
                                }
                            };
                            self.worker.make_thumbnail(&cx, job).await
                        }
                        other => {
                            ::core::result::Result::Err(crate::apsa::db::JobError::Fatal { reason: ::std::format!("unknown job ordinal {other}") })
                        }
                    }
                })
            }
        }
    }
}

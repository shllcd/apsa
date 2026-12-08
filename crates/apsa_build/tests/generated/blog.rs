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
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TableDescriptor {
        pub name: &'static str,
        pub primary_key: &'static str,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct IndexKeyDescriptor {
        pub field: &'static str,
        pub is_multi: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct IndexDescriptor {
        pub name: &'static str,
        pub keys: &'static [IndexKeyDescriptor],
        pub is_unique: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct BucketDescriptor {
        pub name: &'static str,
        pub key: &'static str,
        pub max_bytes: ::core::option::Option<u64>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct ReferenceDescriptor {
        pub field: &'static str,
        pub table: &'static str,
        pub key: &'static str,
        pub cascade: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct JobDescriptor {
        pub queue: &'static str,
        pub job: &'static str,
        pub ordinal: u16,
        pub priority: u8,
        pub lease_ms: u64,
        pub max_retries: u32,
        pub dedup_field: ::core::option::Option<&'static str>,
    }

    pub fn open(path: impl ::std::convert::AsRef<::std::path::Path>) -> crate::apsa::db::Result<crate::apsa::db::Store> {
        crate::apsa::db::Store::open_writer(path, ::core::default::Default::default())
    }

    pub fn open_with(path: impl ::std::convert::AsRef<::std::path::Path>, options: crate::apsa::db::OpenOptions) -> crate::apsa::db::Result<crate::apsa::db::Store> {
        crate::apsa::db::Store::open_writer(path, options)
    }

    pub fn migrator() -> crate::apsa::db::Migrator {
        crate::migrations::migrator()
    }

    pub mod users {
        pub const TABLE: super::TableDescriptor = super::TableDescriptor { name: "users", primary_key: "id" };

        pub const INDEXES: &[super::IndexDescriptor] = &[
        ];

        pub const BUCKETS: &[super::BucketDescriptor] = &[
        ];

        pub const REFERENCES: &[super::ReferenceDescriptor] = &[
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
        pub const TABLE: super::TableDescriptor = super::TableDescriptor { name: "posts", primary_key: "id" };

        pub const INDEXES: &[super::IndexDescriptor] = &[
            super::IndexDescriptor {
                name: "by_slug",
                keys: &[
                    super::IndexKeyDescriptor { field: "slug", is_multi: false },
                ],
                is_unique: true,
            },
            super::IndexDescriptor {
                name: "by_author",
                keys: &[
                    super::IndexKeyDescriptor { field: "author", is_multi: false },
                    super::IndexKeyDescriptor { field: "created", is_multi: false },
                ],
                is_unique: false,
            },
            super::IndexDescriptor {
                name: "by_feed",
                keys: &[
                    super::IndexKeyDescriptor { field: "state", is_multi: false },
                    super::IndexKeyDescriptor { field: "changed", is_multi: false },
                ],
                is_unique: false,
            },
            super::IndexDescriptor {
                name: "by_tag",
                keys: &[
                    super::IndexKeyDescriptor { field: "tags", is_multi: true },
                    super::IndexKeyDescriptor { field: "changed", is_multi: false },
                ],
                is_unique: false,
            },
        ];

        pub const BUCKETS: &[super::BucketDescriptor] = &[
            super::BucketDescriptor { name: "body", key: "id", max_bytes: ::core::option::Option::Some(4194304) },
            super::BucketDescriptor { name: "preview", key: "id", max_bytes: ::core::option::Option::Some(524288) },
        ];

        pub const REFERENCES: &[super::ReferenceDescriptor] = &[
            super::ReferenceDescriptor { field: "author", table: "users", key: "id", cascade: true },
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
            pub const BUCKET: super::super::BucketDescriptor = super::super::BucketDescriptor { name: "body", key: "id", max_bytes: ::core::option::Option::Some(4194304) };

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
            pub const BUCKET: super::super::BucketDescriptor = super::super::BucketDescriptor { name: "preview", key: "id", max_bytes: ::core::option::Option::Some(524288) };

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
        pub const SEND_WELCOME: super::JobDescriptor = super::JobDescriptor { queue: "Jobs", job: "SendWelcome", ordinal: 1, priority: 1, lease_ms: 60000, max_retries: 5, dedup_field: ::core::option::Option::Some("user_id") };

        pub const MAKE_THUMBNAIL: super::JobDescriptor = super::JobDescriptor { queue: "Jobs", job: "MakeThumbnail", ordinal: 2, priority: 1, lease_ms: 300000, max_retries: 3, dedup_field: ::core::option::Option::Some("post_id") };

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


        pub fn send_welcome(tx: &mut crate::apsa::db::WriteTx<'_>, job: SendWelcome) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push(tx, &SEND_WELCOME, job, ::core::default::Default::default())
        }

        pub fn send_welcome_with(tx: &mut crate::apsa::db::WriteTx<'_>, job: SendWelcome, options: crate::apsa::db::PushOptions) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push(tx, &SEND_WELCOME, job, options)
        }

        pub fn make_thumbnail(tx: &mut crate::apsa::db::WriteTx<'_>, job: MakeThumbnail) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push(tx, &MAKE_THUMBNAIL, job, ::core::default::Default::default())
        }

        pub fn make_thumbnail_with(tx: &mut crate::apsa::db::WriteTx<'_>, job: MakeThumbnail, options: crate::apsa::db::PushOptions) -> crate::apsa::db::Result<crate::apsa::db::PushOutcome> {
            crate::apsa::db::push(tx, &MAKE_THUMBNAIL, job, options)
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
    }
}

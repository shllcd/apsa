#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Visibility {
    Private,
    Public,
    Unknown(u8),
}

impl crate::apsa::codec::Encode for Visibility {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {
        match self {
            Self::Private => w.tag(0u32, false),
            Self::Public => w.tag(1u32, false),
            Self::Unknown(value) => w.tag(u32::from(*value), false),
        }
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        match self {
            Self::Private => ::core::option::Option::Some(1),
            Self::Public => ::core::option::Option::Some(1),
            Self::Unknown(value) => ::core::option::Option::Some((64 - (u64::from(*value) << 1 | 1).leading_zeros() as usize).div_ceil(7)),
        }
    }
}

impl<'de> crate::apsa::codec::Decode<'de> for Visibility {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {
        match r.tag()? {
            (0u32, false) => ::core::result::Result::Ok(Self::Private),
            (0u32, true) => ::core::result::Result::Err(crate::apsa::codec::Error::UnexpectedPayload { ty: "Visibility", index: 0u32 }),
            (1u32, false) => ::core::result::Result::Ok(Self::Public),
            (1u32, true) => ::core::result::Result::Err(crate::apsa::codec::Error::UnexpectedPayload { ty: "Visibility", index: 1u32 }),
            (index, has_payload) => {
                if has_payload { r.skip_frame()?; }
                ::core::convert::TryFrom::try_from(index).map(Self::Unknown).map_err(|_| crate::apsa::codec::Error::UnknownVariant { ty: "Visibility", index })
            }
        }
    }
}


#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum NoteError {
    NotFound {
        id: crate::apsa::Uuid,
    },
    QuotaExceeded {
        limit: u32,
    },
    Unknown { id: u32, payload: crate::apsa::Bytes },
}

impl crate::apsa::codec::Encode for NoteError {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

        match self {
            Self::NotFound { id } => {
                w.tag(1u32, true);
                w.frame(0u64, |w| {
                    crate::apsa::codec::Encode::encode(&id, w);
                });
            }
            Self::QuotaExceeded { limit } => {
                w.tag(2u32, true);
                w.frame(0u64, |w| {
                    crate::apsa::codec::Encode::encode(&limit, w);
                });
            }
            Self::Unknown { id, payload } => {
                w.tag(*id, !payload.is_empty());
                w.bytes(&payload[..]);
            }
        }
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        match self {
            Self::NotFound { id } => {
                let mut size = 0usize;
                let mask = 0u64;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&id)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                let frame = size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))?;
                frame.checked_add(1)
            }
            Self::QuotaExceeded { limit } => {
                let mut size = 0usize;
                let mask = 0u64;
                if mask != 0 {
                    size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
                }
                size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&limit)?)?;
                let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
                let frame = size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))?;
                frame.checked_add(1)
            }
            Self::Unknown { id, payload } => {
                (64 - ((u64::from(*id) << 1) | u64::from(!payload.is_empty()) | 1).leading_zeros() as usize).div_ceil(7).checked_add(payload.len())
            }
        }
    }
}

impl<'de> crate::apsa::codec::Decode<'de> for NoteError {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

        match r.tag()? {
            (1u32, true) => {
                let (mut body, _) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self::NotFound {
                    id: crate::apsa::codec::Decode::decode(r)?,
                })
            }
            (1u32, false) => ::core::result::Result::Err(crate::apsa::codec::Error::MissingPayload { ty: "NoteError", index: 1u32 }),
            (2u32, true) => {
                let (mut body, _) = r.frame()?;
                let r = &mut body;
                ::core::result::Result::Ok(Self::QuotaExceeded {
                    limit: crate::apsa::codec::Decode::decode(r)?,
                })
            }
            (2u32, false) => ::core::result::Result::Err(crate::apsa::codec::Error::MissingPayload { ty: "NoteError", index: 2u32 }),
            (index, has_payload) => {
                if has_payload {
                    let raw = r.as_slice();
                    let _ = r.frame()?;
                    let consumed = raw.len() - r.as_slice().len();
                    ::core::result::Result::Ok(Self::Unknown { id: index, payload: crate::apsa::Bytes::copy_from_slice(&raw[..consumed]) })
                } else {
                ::core::result::Result::Ok(Self::Unknown { id: index, payload: crate::apsa::Bytes::new() })
            }
        }
    }
}
}


#[derive(Debug, Clone, PartialEq)]
pub struct CreateNoteReq {
    pub title: ::std::string::String,
    pub visibility: Visibility,
    pub tags: ::std::vec::Vec<::std::string::String>,
    pub body: crate::apsa::Bytes,
}

impl crate::apsa::codec::Encode for CreateNoteReq {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

        w.frame(0u64, |w| {
            crate::apsa::codec::Encode::encode(&self.title, w);
            crate::apsa::codec::Encode::encode(&self.visibility, w);
            crate::apsa::codec::Encode::encode(&self.tags, w);
            crate::apsa::codec::Encode::encode(&self.body, w);
        });
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        let mut size = 0usize;
        let mask = 0u64;
        if mask != 0 {
            size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
        }
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.title)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.visibility)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.tags)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.body)?)?;
        let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
        size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
    }
}

impl<'de> crate::apsa::codec::Decode<'de> for CreateNoteReq {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

        let (mut body, _) = r.frame()?;
        let r = &mut body;
        ::core::result::Result::Ok(Self {
            title: crate::apsa::codec::Decode::decode(r)?,
            visibility: if r.is_empty() { Visibility::Private } else { crate::apsa::codec::Decode::decode(r)? },
            tags: crate::apsa::codec::Decode::decode(r)?,
            body: crate::apsa::codec::Decode::decode(r)?,
        })
    }
}


#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub id: crate::apsa::Uuid,
    pub title: ::std::string::String,
    pub visibility: Visibility,
    pub created: crate::apsa::Timestamp,
    pub updated: ::core::option::Option<crate::apsa::Timestamp>,
}

impl crate::apsa::codec::Encode for Note {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

        w.frame(u64::from(self.updated.is_some()), |w| {
            crate::apsa::codec::Encode::encode(&self.id, w);
            crate::apsa::codec::Encode::encode(&self.title, w);
            crate::apsa::codec::Encode::encode(&self.visibility, w);
            crate::apsa::codec::Encode::encode(&self.created, w);
            if let ::core::option::Option::Some(value) = &self.updated {
                crate::apsa::codec::Encode::encode(value, w);
            }
        });
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        let mut size = 0usize;
        let mask = u64::from(self.updated.is_some());
        if mask != 0 {
            size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
        }
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.id)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.title)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.visibility)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.created)?)?;
        if let ::core::option::Option::Some(value) = &self.updated {
            size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
        }
        let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
        size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
    }
}

impl<'de> crate::apsa::codec::Decode<'de> for Note {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

        let (mut body, mask) = r.frame()?;
        let r = &mut body;
        ::core::result::Result::Ok(Self {
            id: crate::apsa::codec::Decode::decode(r)?,
            title: crate::apsa::codec::Decode::decode(r)?,
            visibility: if r.is_empty() { Visibility::Private } else { crate::apsa::codec::Decode::decode(r)? },
            created: crate::apsa::codec::Decode::decode(r)?,
            updated: if mask & (1u64 << 0) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
        })
    }
}


pub const NOTES_SERVICE: &str = "notes.v1.Notes";

pub trait NotesService: ::core::marker::Send + ::core::marker::Sync + 'static {
    fn list(&self, cx: &crate::apsa::Ctx, req: super::common::PageReq) -> impl ::core::future::Future<Output = ::core::result::Result<super::common::Page<Note>, crate::apsa::RpcError>> + ::core::marker::Send;
    fn create(&self, cx: &crate::apsa::Ctx, req: CreateNoteReq) -> impl ::core::future::Future<Output = ::core::result::Result<Note, crate::apsa::CallError<NoteError>>> + ::core::marker::Send;
}

#[derive(Clone)]
pub struct NotesServer<T> {
    inner: ::std::sync::Arc<T>,
}

impl<T> NotesServer<T> {
    pub fn new(inner: T) -> Self {
        Self { inner: ::std::sync::Arc::new(inner) }
    }
}

impl<T: NotesService> crate::apsa::Service for NotesServer<T> {
    async fn call<'a>(
        &'a self,
        cx: &'a crate::apsa::Ctx,
        req: crate::apsa::wire::Request,
        ) -> ::core::result::Result<crate::apsa::wire::Response, crate::apsa::RpcError> {
        if req.service != NOTES_SERVICE {
            return ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::NotFound, "unknown service"));
        }
        let method = match req.method_id {
            ::core::option::Option::Some(id) => id,
            ::core::option::Option::None => match req.method.as_str() {
                "List" => 1u16,
                "Create" => 2u16,
                _ => return ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::Unimplemented, "unknown method")),
            }
        };
        match method {
            1u16 => {
                let input = match crate::apsa::codec::from_slice::<super::common::PageReq>(&req.body) {
                    ::core::result::Result::Ok(input) => input,
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::Protocol, error.to_string()));
                    }
                };
                let cx = cx.with_service(NOTES_SERVICE).with_method("List").with_idempotent(true);
                match self.inner.list(&cx, input).await {
                    ::core::result::Result::Ok(output) => ::core::result::Result::Ok(crate::apsa::wire::Response::ok(crate::apsa::Bytes::from(crate::apsa::codec::to_vec(&output)))),
                    ::core::result::Result::Err(error) => ::core::result::Result::Err(error),
                }
            }
            2u16 => {
                let input = match crate::apsa::codec::from_slice::<CreateNoteReq>(&req.body) {
                    ::core::result::Result::Ok(input) => input,
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::Protocol, error.to_string()));
                    }
                };
                let cx = cx.with_service(NOTES_SERVICE).with_method("Create").with_idempotent(false);
                match self.inner.create(&cx, input).await {
                    ::core::result::Result::Ok(output) => ::core::result::Result::Ok(crate::apsa::wire::Response::ok(crate::apsa::Bytes::from(crate::apsa::codec::to_vec(&output)))),
                    ::core::result::Result::Err(error) => match error {
                        crate::apsa::CallError::Domain(domain) => ::core::result::Result::Err(
                            crate::apsa::RpcError::new(crate::apsa::Code::InvalidArgument, "domain error").with_detail(&domain),
                        ),
                        crate::apsa::CallError::Rpc(rpc) => ::core::result::Result::Err(rpc),
                    },
                }
            }
            _ => ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::Unimplemented, "unknown method")),
        }
    }
}

impl<T: NotesService> crate::apsa::Routable for NotesServer<T> {
    const NAME: &'static str = NOTES_SERVICE;
}

#[derive(Clone)]
pub struct NotesClient {
    channel: crate::apsa::Channel,
}

impl NotesClient {
    pub fn new(channel: crate::apsa::Channel) -> Self {
        Self { channel }
    }

    pub async fn list(&self, cx: &crate::apsa::Ctx, req: super::common::PageReq) -> ::core::result::Result<super::common::Page<Note>, crate::apsa::RpcError> {
        let cx = cx.with_idempotent(true).with_service(NOTES_SERVICE).with_method("List");
        let mut headers = crate::apsa::wire::Metadata::new();
        for (name, value) in cx.metadata() {
            headers.insert(name.clone(), value.clone());
        }
        let request = crate::apsa::wire::Request {
            service: NOTES_SERVICE.to_owned(),
            method: "List".to_owned(),
            method_id: ::core::option::Option::Some(1u16),
            request_id: ::core::option::Option::Some(cx.request_id()),
            timeout_ms: cx.remaining_ms(),
            headers,
            body: crate::apsa::Bytes::from(crate::apsa::codec::to_vec(&req)),
        };
        let response = self.channel.call(&cx, request).await?;
        match response.body {
            ::core::result::Result::Ok(body) => crate::apsa::codec::from_slice::<super::common::Page<Note>>(&body)
                .map_err(|error| crate::apsa::RpcError::new(crate::apsa::Code::Protocol, error.to_string())),
            ::core::result::Result::Err(error) => {
                let rpc = crate::apsa::RpcError::new(error.code, error.message);
                let rpc = match error.retry_after_ms {
                    ::core::option::Option::Some(retry_after_ms) => rpc.with_retry_after_ms(retry_after_ms),
                    ::core::option::Option::None => rpc,
                };
                ::core::result::Result::Err(rpc)
            }
        }
    }

    pub async fn create(&self, cx: &crate::apsa::Ctx, req: CreateNoteReq) -> ::core::result::Result<Note, crate::apsa::CallError<NoteError>> {
        let cx = cx.with_idempotent(false).with_service(NOTES_SERVICE).with_method("Create");
        let mut headers = crate::apsa::wire::Metadata::new();
        for (name, value) in cx.metadata() {
            headers.insert(name.clone(), value.clone());
        }
        let request = crate::apsa::wire::Request {
            service: NOTES_SERVICE.to_owned(),
            method: "Create".to_owned(),
            method_id: ::core::option::Option::Some(2u16),
            request_id: ::core::option::Option::Some(cx.request_id()),
            timeout_ms: cx.remaining_ms(),
            headers,
            body: crate::apsa::Bytes::from(crate::apsa::codec::to_vec(&req)),
        };
        let response = match self.channel.call(&cx, request).await {
            ::core::result::Result::Ok(response) => response,
            ::core::result::Result::Err(error) => {
                if error.detail_type() == ::core::option::Option::Some(::core::any::type_name::<NoteError>()) {
                    match error.detail::<NoteError>() {
                        ::core::result::Result::Ok(detail) => return ::core::result::Result::Err(crate::apsa::CallError::Domain(detail)),
                        ::core::result::Result::Err(_) => return ::core::result::Result::Err(crate::apsa::CallError::Rpc(error)),
                    }
                } else {
                return ::core::result::Result::Err(crate::apsa::CallError::Rpc(error));
            }
        }
    };
    match response.body {
        ::core::result::Result::Ok(body) => crate::apsa::codec::from_slice::<Note>(&body)
            .map_err(|error| crate::apsa::CallError::Rpc(crate::apsa::RpcError::new(crate::apsa::Code::Protocol, error.to_string()))),
        ::core::result::Result::Err(error) => {
            let rpc = crate::apsa::RpcError::new(error.code, error.message);
            let rpc = match error.retry_after_ms {
                ::core::option::Option::Some(retry_after_ms) => rpc.with_retry_after_ms(retry_after_ms),
                ::core::option::Option::None => rpc,
            };
            if error.detail_type.as_deref() == ::core::option::Option::Some(::core::any::type_name::<NoteError>()) {
                match error.detail_payload.as_deref() {
                    ::core::option::Option::Some(payload) => match crate::apsa::codec::from_slice::<NoteError>(payload) {
                        ::core::result::Result::Ok(detail) => ::core::result::Result::Err(crate::apsa::CallError::Domain(detail)),
                        ::core::result::Result::Err(_) => ::core::result::Result::Err(crate::apsa::CallError::Rpc(crate::apsa::RpcError::new(crate::apsa::Code::Protocol, "invalid domain detail"))),
                    },
                    ::core::option::Option::None => ::core::result::Result::Err(crate::apsa::CallError::Rpc(crate::apsa::RpcError::new(crate::apsa::Code::Protocol, "missing domain detail"))),
                }
            } else {
            ::core::result::Result::Err(crate::apsa::CallError::Rpc(rpc))
        }
    }
}
}
}


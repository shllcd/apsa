#[derive(Debug, Clone, PartialEq)]
pub struct Numbers {
    pub big: u64,
    pub signed: i64,
    pub ratio: f64,
    pub data: crate::apsa::Bytes,
    pub id: crate::apsa::Uuid,
    pub at: crate::apsa::Timestamp,
    pub labels: ::std::collections::BTreeMap<::std::string::String, u32>,
}

impl crate::apsa::codec::Encode for Numbers {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

        w.frame(0u64, |w| {
            crate::apsa::codec::Encode::encode(&self.big, w);
            crate::apsa::codec::Encode::encode(&self.signed, w);
            crate::apsa::codec::Encode::encode(&self.ratio, w);
            crate::apsa::codec::Encode::encode(&self.data, w);
            crate::apsa::codec::Encode::encode(&self.id, w);
            crate::apsa::codec::Encode::encode(&self.at, w);
            crate::apsa::codec::Encode::encode(&self.labels, w);
        });
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        let mut size = 0usize;
        let mask = 0u64;
        if mask != 0 {
            size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
        }
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.big)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.signed)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.ratio)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.data)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.id)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.at)?)?;
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.labels)?)?;
        let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
        size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
    }
}

impl<'de> crate::apsa::codec::Decode<'de> for Numbers {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

        let (mut body, _) = r.frame()?;
        let r = &mut body;
        ::core::result::Result::Ok(Self {
            big: crate::apsa::codec::Decode::decode(r)?,
            signed: crate::apsa::codec::Decode::decode(r)?,
            ratio: crate::apsa::codec::Decode::decode(r)?,
            data: crate::apsa::codec::Decode::decode(r)?,
            id: crate::apsa::codec::Decode::decode(r)?,
            at: crate::apsa::codec::Decode::decode(r)?,
            labels: crate::apsa::codec::Decode::decode(r)?,
        })
    }
}


pub const NUMBERS_API_SERVICE: &str = "numbers.NumbersApi";

pub trait NumbersApiService: ::core::marker::Send + ::core::marker::Sync + 'static {
    fn echo(&self, cx: &crate::apsa::Ctx, req: Numbers) -> impl ::core::future::Future<Output = ::core::result::Result<Numbers, crate::apsa::RpcError>> + ::core::marker::Send;
}

#[derive(Clone)]
pub struct NumbersApiServer<T> {
    inner: ::std::sync::Arc<T>,
}

impl<T> NumbersApiServer<T> {
    pub fn new(inner: T) -> Self {
        Self { inner: ::std::sync::Arc::new(inner) }
    }
}

impl<T: NumbersApiService> crate::apsa::Service for NumbersApiServer<T> {
    async fn call<'a>(
        &'a self,
        cx: &'a crate::apsa::Ctx,
        req: crate::apsa::wire::Request,
        ) -> ::core::result::Result<crate::apsa::wire::Response, crate::apsa::RpcError> {
        if req.service != NUMBERS_API_SERVICE {
            return ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::NotFound, "unknown service"));
        }
        let method = match req.method_id {
            ::core::option::Option::Some(id) => id,
            ::core::option::Option::None => match req.method.as_str() {
                "Echo" => 1u16,
                _ => return ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::Unimplemented, "unknown method")),
            }
        };
        match method {
            1u16 => {
                let input = match crate::apsa::codec::from_slice::<Numbers>(&req.body) {
                    ::core::result::Result::Ok(input) => input,
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::Protocol, error.to_string()));
                    }
                };
                let cx = cx.with_service(NUMBERS_API_SERVICE).with_method("Echo").with_idempotent(false);
                match self.inner.echo(&cx, input).await {
                    ::core::result::Result::Ok(output) => ::core::result::Result::Ok(crate::apsa::wire::Response::ok(crate::apsa::Bytes::from(crate::apsa::codec::to_vec(&output)))),
                    ::core::result::Result::Err(error) => ::core::result::Result::Err(error),
                }
            }
            _ => ::core::result::Result::Err(crate::apsa::RpcError::new(crate::apsa::Code::Unimplemented, "unknown method")),
        }
    }
}

impl<T: NumbersApiService> crate::apsa::Routable for NumbersApiServer<T> {
    const NAME: &'static str = NUMBERS_API_SERVICE;
}

#[derive(Clone)]
pub struct NumbersApiClient {
    channel: crate::apsa::Channel,
}

impl NumbersApiClient {
    pub fn new(channel: crate::apsa::Channel) -> Self {
        Self { channel }
    }

    pub async fn echo(&self, cx: &crate::apsa::Ctx, req: Numbers) -> ::core::result::Result<Numbers, crate::apsa::RpcError> {
        let cx = cx.with_idempotent(false).with_service(NUMBERS_API_SERVICE).with_method("Echo");
        let mut headers = crate::apsa::wire::Metadata::new();
        for (name, value) in cx.metadata() {
            headers.insert(name.clone(), value.clone());
        }
        let request = crate::apsa::wire::Request {
            service: NUMBERS_API_SERVICE.to_owned(),
            method: "Echo".to_owned(),
            method_id: ::core::option::Option::Some(1u16),
            request_id: ::core::option::Option::Some(cx.request_id()),
            timeout_ms: cx.remaining_ms(),
            headers,
            body: crate::apsa::Bytes::from(crate::apsa::codec::to_vec(&req)),
        };
        let response = self.channel.call(&cx, request).await?;
        match response.body {
            ::core::result::Result::Ok(body) => crate::apsa::codec::from_slice::<Numbers>(&body)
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
}


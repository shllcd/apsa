#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub items: ::std::vec::Vec<T>,
    pub next: ::core::option::Option<::std::string::String>,
}

impl<T: crate::apsa::codec::Encode> crate::apsa::codec::Encode for Page<T> {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

        w.frame(u64::from(self.next.is_some()), |w| {
            crate::apsa::codec::Encode::encode(&self.items, w);
            if let ::core::option::Option::Some(value) = &self.next {
                crate::apsa::codec::Encode::encode(value, w);
            }
        });
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        let mut size = 0usize;
        let mask = u64::from(self.next.is_some());
        if mask != 0 {
            size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
        }
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.items)?)?;
        if let ::core::option::Option::Some(value) = &self.next {
            size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
        }
        let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
        size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
    }
}

impl<'de, T: crate::apsa::codec::Decode<'de>> crate::apsa::codec::Decode<'de> for Page<T> {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

        let (mut body, mask) = r.frame()?;
        let r = &mut body;
        ::core::result::Result::Ok(Self {
            items: crate::apsa::codec::Decode::decode(r)?,
            next: if mask & (1u64 << 0) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
        })
    }
}


#[derive(Debug, Clone, PartialEq)]
pub struct PageReq {
    pub limit: u32,
    pub cursor: ::core::option::Option<::std::string::String>,
}

impl crate::apsa::codec::Encode for PageReq {
    fn encode(&self, w: &mut crate::apsa::codec::wire::Writer) {

        w.frame(u64::from(self.cursor.is_some()), |w| {
            crate::apsa::codec::Encode::encode(&self.limit, w);
            if let ::core::option::Option::Some(value) = &self.cursor {
                crate::apsa::codec::Encode::encode(value, w);
            }
        });
    }

    fn size_hint_bytes(&self) -> ::core::option::Option<usize> {
        let mut size = 0usize;
        let mask = u64::from(self.cursor.is_some());
        if mask != 0 {
            size = size.checked_add((64 - (mask | 1).leading_zeros() as usize).div_ceil(7))?;
        }
        size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(&self.limit)?)?;
        if let ::core::option::Option::Some(value) = &self.cursor {
            size = size.checked_add(crate::apsa::codec::Encode::size_hint_bytes(value)?)?;
        }
        let header = ((u64::try_from(size).ok()?) << 1) | u64::from(mask != 0);
        size.checked_add((64 - (header | 1).leading_zeros() as usize).div_ceil(7))
    }
}

impl<'de> crate::apsa::codec::Decode<'de> for PageReq {
    fn decode(r: &mut crate::apsa::codec::wire::Reader<'de>) -> ::core::result::Result<Self, crate::apsa::codec::Error> {

        let (mut body, mask) = r.frame()?;
        let r = &mut body;
        ::core::result::Result::Ok(Self {
            limit: if r.is_empty() { 50u32 } else { crate::apsa::codec::Decode::decode(r)? },
            cursor: if mask & (1u64 << 0) != 0 { ::core::option::Option::Some(crate::apsa::codec::Decode::decode(r)?) } else { ::core::option::Option::None },
        })
    }
}



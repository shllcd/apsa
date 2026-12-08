use alloc::vec::Vec;

use crate::Error;

pub const PROTOCOL_VERSION: u8 = 1;
pub const PREFIX_BYTES: usize = 4;
pub const HEADER_BYTES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Request = 0,
    Response = 1,
}

impl Kind {
    fn from_u8(value: u8) -> Result<Self, Error> {
        match value {
            0 => Ok(Self::Request),
            1 => Ok(Self::Response),
            other => Err(Error::InvalidKind(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub version: u8,
    pub kind: Kind,
    pub call_id: u64,
    pub length_bytes: usize,
}

impl FrameHeader {
    pub fn new(kind: Kind, call_id: u64, body_bytes: usize, max_frame_bytes: usize) -> Result<Self, Error> {
        let length_bytes = HEADER_BYTES.checked_add(body_bytes).ok_or(Error::FrameLengthOverflow { length_bytes: body_bytes })?;
        if length_bytes > u32::MAX as usize {
            return Err(Error::FrameLengthOverflow { length_bytes });
        }
        let total_bytes = PREFIX_BYTES.checked_add(length_bytes).ok_or(Error::FrameLengthOverflow { length_bytes })?;
        if total_bytes > max_frame_bytes {
            return Err(Error::FrameTooLarge { length_bytes, max_frame_bytes });
        }
        Ok(Self { version: PROTOCOL_VERSION, kind, call_id, length_bytes })
    }

    pub fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        let length_bytes = u32::try_from(self.length_bytes).map_err(|_| Error::FrameLengthOverflow { length_bytes: self.length_bytes })?;
        out.extend_from_slice(&length_bytes.to_be_bytes());
        out.push(self.version);
        out.push(self.kind as u8);
        out.extend_from_slice(&self.call_id.to_be_bytes());
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame<'de> {
    pub kind: Kind,
    pub call_id: u64,
    pub body: &'de [u8],
}

pub fn decode_length_prefix(prefix: &[u8; PREFIX_BYTES], max_frame_bytes: usize) -> Result<usize, Error> {
    let length_bytes = u32::from_be_bytes(*prefix) as usize;
    if length_bytes < HEADER_BYTES {
        return Err(Error::FrameTooShort { length_bytes, header_bytes: HEADER_BYTES });
    }
    let total_bytes = PREFIX_BYTES.checked_add(length_bytes).ok_or(Error::FrameLengthOverflow { length_bytes })?;
    if total_bytes > max_frame_bytes {
        return Err(Error::FrameTooLarge { length_bytes, max_frame_bytes });
    }
    Ok(length_bytes)
}

pub fn decode_frame_header(input: &[u8], max_frame_bytes: usize) -> Result<FrameHeader, Error> {
    let prefix = input.get(..PREFIX_BYTES).ok_or(Error::Codec(apsa_codec::Error::Eof))?;
    let prefix = prefix.try_into().map_err(|_| Error::Codec(apsa_codec::Error::Eof))?;
    let length_bytes = decode_length_prefix(prefix, max_frame_bytes)?;
    if input.len() < PREFIX_BYTES + HEADER_BYTES {
        return Err(Error::Codec(apsa_codec::Error::Eof));
    }
    let version = input[PREFIX_BYTES];
    let kind = Kind::from_u8(input[PREFIX_BYTES + 1])?;
    let call_id = u64::from_be_bytes(
        input[PREFIX_BYTES + 2..PREFIX_BYTES + HEADER_BYTES].try_into().map_err(|_| Error::Codec(apsa_codec::Error::Eof))?,
    );
    Ok(FrameHeader { version, kind, call_id, length_bytes })
}

pub fn decode_frame(input: &[u8], max_frame_bytes: usize) -> Result<(Frame<'_>, usize), Error> {
    let header = decode_frame_header(input, max_frame_bytes)?;
    if header.version != PROTOCOL_VERSION {
        return Err(Error::UnsupportedVersion(header.version));
    }
    let total_bytes = PREFIX_BYTES + header.length_bytes;
    let body_start = PREFIX_BYTES + HEADER_BYTES;
    let body = input.get(body_start..total_bytes).ok_or(Error::Codec(apsa_codec::Error::Eof))?;
    Ok((Frame { kind: header.kind, call_id: header.call_id, body }, total_bytes))
}

pub fn encode_frame(kind: Kind, call_id: u64, body: &[u8], max_frame_bytes: usize) -> Result<Vec<u8>, Error> {
    let length_bytes = FrameHeader::new(kind, call_id, body.len(), max_frame_bytes)?.length_bytes;
    let mut out = Vec::with_capacity(PREFIX_BYTES + length_bytes);
    encode_frame_into(kind, call_id, body, max_frame_bytes, &mut out)?;
    Ok(out)
}

pub fn encode_frame_into(kind: Kind, call_id: u64, body: &[u8], max_frame_bytes: usize, out: &mut Vec<u8>) -> Result<(), Error> {
    let header = FrameHeader::new(kind, call_id, body.len(), max_frame_bytes)?;
    header.encode_into(out)?;
    out.extend_from_slice(body);
    Ok(())
}

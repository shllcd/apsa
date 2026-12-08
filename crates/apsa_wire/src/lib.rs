#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod code;
mod error;
mod frame;
mod message;
mod metadata;

pub use code::Code;
pub use error::Error;
pub use frame::{
    Frame, FrameHeader, HEADER_BYTES, Kind, PREFIX_BYTES, PROTOCOL_VERSION, decode_frame, decode_frame_header, encode_frame,
    encode_frame_into,
};
pub use message::{MAX_DETAIL_TYPE_BYTES, Request, Response, WireErrorResponse};
pub use metadata::{HeaderName, HeaderValue, MAX_HEADER_NAME_BYTES, MAX_HEADER_VALUE_BYTES, Metadata, MetadataLimits};

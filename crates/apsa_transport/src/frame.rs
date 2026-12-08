use apsa_core::{Code, RpcError};
use apsa_wire::{FrameHeader, HEADER_BYTES, Kind, PREFIX_BYTES, PROTOCOL_VERSION, decode_frame_header, decode_length_prefix};
use bytes::Bytes;
use futures_io::{AsyncRead, AsyncWrite};
use futures_lite::io::{AsyncReadExt, AsyncWriteExt};

pub(crate) struct OwnedFrame {
    pub kind: Kind,
    pub call_id: u64,
    pub body: Bytes,
}

pub(crate) struct FrameError {
    pub error: RpcError,
    pub call_id: Option<u64>,
}

pub(crate) async fn read_frame(stream: &mut (impl AsyncRead + Unpin), max_message_bytes: usize) -> Result<Option<OwnedFrame>, FrameError> {
    let max_frame_bytes = max_frame_bytes(max_message_bytes);
    let mut prefix = [0u8; PREFIX_BYTES];
    let mut filled = 0;
    while filled < PREFIX_BYTES {
        match stream.read(&mut prefix[filled..]).await {
            Ok(0) if filled == 0 => return Ok(None),
            Ok(0) => return Err(failure(Code::Protocol, "connection closed mid-frame", None)),
            Ok(read) => filled += read,
            Err(error) => return Err(failure(Code::Unavailable, error.to_string(), None)),
        }
    }
    let length_bytes = match decode_length_prefix(&prefix, max_frame_bytes) {
        Ok(length_bytes) => length_bytes,
        Err(error) => return Err(failure(error.code(), error.to_string(), None)),
    };
    let mut frame = vec![0u8; PREFIX_BYTES + length_bytes];
    frame[..PREFIX_BYTES].copy_from_slice(&prefix);
    if let Err(error) = stream.read_exact(&mut frame[PREFIX_BYTES..]).await {
        return Err(failure(Code::Unavailable, error.to_string(), None));
    }
    let header = match decode_frame_header(&frame, max_frame_bytes) {
        Ok(header) => header,
        Err(error) => return Err(failure(error.code(), error.to_string(), None)),
    };
    if header.version != PROTOCOL_VERSION {
        return Err(failure(Code::UnsupportedFormat, format!("unsupported protocol version {}", header.version), Some(header.call_id)));
    }
    let body = Bytes::copy_from_slice(&frame[PREFIX_BYTES + HEADER_BYTES..]);
    Ok(Some(OwnedFrame { kind: header.kind, call_id: header.call_id, body }))
}

pub(crate) async fn write_frame(
    stream: &mut (impl AsyncWrite + Unpin),
    kind: Kind,
    call_id: u64,
    body: &[u8],
    max_message_bytes: usize,
) -> Result<(), RpcError> {
    let header = FrameHeader::new(kind, call_id, body.len(), max_frame_bytes(max_message_bytes)).map_err(RpcError::from)?;
    let mut prefix = Vec::with_capacity(PREFIX_BYTES + HEADER_BYTES);
    header.encode_into(&mut prefix).map_err(RpcError::from)?;
    let written = async {
        stream.write_all(&prefix).await?;
        stream.write_all(body).await?;
        stream.flush().await
    }
    .await;
    written.map_err(|error| RpcError::new(Code::Unavailable, error.to_string()))
}

fn max_frame_bytes(max_message_bytes: usize) -> usize {
    PREFIX_BYTES.saturating_add(HEADER_BYTES).saturating_add(max_message_bytes)
}

fn failure(code: Code, message: impl Into<String>, call_id: Option<u64>) -> FrameError {
    FrameError { error: RpcError::new(code, message), call_id }
}

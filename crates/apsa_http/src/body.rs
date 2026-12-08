use bytes::{Buf, Bytes, BytesMut};
use futures_io::{AsyncRead, AsyncWrite};
use futures_lite::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::HttpError;
use crate::head::{self, HeadLimits, RequestHead, ResponseHead, Scanned};

const READ_CHUNK_BYTES: usize = 2048;

pub(crate) struct Buffered<S> {
    stream: S,
    pending: BytesMut,
}

impl<S> Buffered<S> {
    pub(crate) fn new(stream: S) -> Self {
        Self { stream, pending: BytesMut::new() }
    }
}

impl<S: AsyncRead + Unpin> Buffered<S> {
    pub(crate) async fn read_request_head(&mut self, limits: &HeadLimits) -> Result<Option<RequestHead>, HttpError> {
        self.read_head(limits, head::parse_request).await
    }

    pub(crate) async fn read_response_head(&mut self, limits: &HeadLimits) -> Result<Option<ResponseHead>, HttpError> {
        self.read_head(limits, head::parse_response).await
    }

    pub(crate) async fn read_body(&mut self, length_bytes: usize, max_message_bytes: usize) -> Result<Bytes, HttpError> {
        if length_bytes > max_message_bytes {
            return Err(HttpError::BodyTooLarge { length_bytes, max_message_bytes });
        }
        if self.pending.len() >= length_bytes {
            return Ok(self.pending.split_to(length_bytes).freeze());
        }
        let mut body = std::mem::take(&mut self.pending);
        body.reserve(length_bytes - body.len());
        let mut chunk = [0u8; READ_CHUNK_BYTES];
        while body.len() < length_bytes {
            let want = (length_bytes - body.len()).min(chunk.len());
            let read = self.stream.read(&mut chunk[..want]).await?;
            if read == 0 {
                return Err(HttpError::ShortBody { expected_bytes: length_bytes, actual_bytes: body.len() });
            }
            body.extend_from_slice(&chunk[..read]);
        }
        Ok(body.freeze())
    }

    async fn read_head<T>(
        &mut self,
        limits: &HeadLimits,
        parse: fn(&[u8], &HeadLimits) -> Result<Scanned<T>, HttpError>,
    ) -> Result<Option<T>, HttpError> {
        loop {
            match parse(&self.pending, limits)? {
                Scanned::Complete { value, consumed } => {
                    self.pending.advance(consumed);
                    return Ok(Some(value));
                }
                Scanned::Incomplete => {}
            }
            if self.pending.len() >= limits.max_head_bytes {
                return Err(HttpError::HeadTooLarge { max_head_bytes: limits.max_head_bytes });
            }
            let mut chunk = [0u8; READ_CHUNK_BYTES];
            let want = (limits.max_head_bytes - self.pending.len()).min(chunk.len());
            let read = self.stream.read(&mut chunk[..want]).await?;
            if read == 0 {
                return if self.pending.is_empty() { Ok(None) } else { Err(HttpError::MalformedHead) };
            }
            self.pending.extend_from_slice(&chunk[..read]);
        }
    }
}

impl<S: AsyncWrite + Unpin> Buffered<S> {
    pub(crate) async fn write(&mut self, bytes: &[u8]) -> Result<(), HttpError> {
        self.stream.write_all(bytes).await?;
        Ok(())
    }

    pub(crate) async fn flush(&mut self) -> Result<(), HttpError> {
        self.stream.flush().await?;
        Ok(())
    }
}

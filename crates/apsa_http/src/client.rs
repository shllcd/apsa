use apsa_codec::wire::Reader;
use apsa_core::{Code, Ctx};
use apsa_wire::{Request, Response, WireErrorResponse};
use bytes::Bytes;
use futures_io::{AsyncRead, AsyncWrite};

use crate::body::Buffered;
use crate::error::HttpError;
use crate::gateway::HttpLimits;
use crate::head;
use crate::media;
use crate::metadata;
use crate::route::Route;

#[derive(Debug, Clone)]
pub struct HttpExchange {
    pub response: Response,
    pub is_reusable: bool,
}

pub async fn exchange<S>(stream: S, cx: &Ctx, request: Request, limits: &HttpLimits) -> Result<HttpExchange, HttpError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let Some(route) = Route::new(&request.service, &request.method) else {
        return Err(HttpError::InvalidRoute { target: format!("/{}/{}", request.service, request.method) });
    };
    let body = Bytes::from(apsa_codec::to_vec(&request));
    if body.len() > limits.max_message_bytes {
        return Err(HttpError::BodyTooLarge { length_bytes: body.len(), max_message_bytes: limits.max_message_bytes });
    }
    let mut connection = Buffered::new(stream);
    connection.write(&head::encode_request(&route.target(), cx.request_id(), body.len())).await?;
    connection.write(&body).await?;
    connection.flush().await?;

    let Some(head) = connection.read_response_head(&limits.head_limits()).await? else {
        return Err(HttpError::MalformedHead);
    };
    let body = connection.read_body(head.content_length(), limits.max_message_bytes).await?;
    let status = head.status();
    let mut is_reusable = head.is_keep_alive() && !status.is_server_error();
    let is_media_type = head.is_apsa_media_type();
    let is_version = metadata::find(head.headers(), media::VERSION).is_none_or(|value| media::is_supported_version(value.as_str()));
    let decoded = if is_media_type && is_version { Response::decode_from(&mut Reader::new(&body), &limits.metadata).ok() } else { None };
    let response = match decoded {
        Some(response) => response,
        None if status.is_error() => Response::error(WireErrorResponse::new(status.code(), status.reason())),
        None => {
            is_reusable = false;
            Response::error(WireErrorResponse::new(Code::Protocol, protocol_message(is_media_type, is_version)))
        }
    };
    Ok(HttpExchange { response, is_reusable })
}

fn protocol_message(is_media_type: bool, is_version: bool) -> &'static str {
    if !is_version {
        "unsupported protocol version"
    } else if !is_media_type {
        "response media type is not application/apsa"
    } else {
        "response body is not a wire envelope"
    }
}

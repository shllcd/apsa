use std::time::Duration;

use apsa_core::Shutdown;
use futures_io::{AsyncRead, AsyncWrite};
use futures_lite::future;
use uuid::Uuid;

use crate::body::Buffered;
use crate::error::HttpError;
use crate::gateway::{HttpGateway, HttpResponse};
use crate::head::RequestHead;
use crate::metadata;

enum Waited {
    Head(Result<Option<RequestHead>, HttpError>),
    Idle,
    Shutdown,
}

pub async fn serve_connection<S>(stream: S, gateway: &HttpGateway, shutdown: &Shutdown) -> Result<(), HttpError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let limits = *gateway.limits();
    let head_limits = limits.head_limits();
    let mut connection = Buffered::new(stream);
    loop {
        if shutdown.is_triggered() {
            return Ok(());
        }
        let waited = future::or(
            future::or(async { Waited::Head(connection.read_request_head(&head_limits).await) }, async {
                async_io::Timer::after(Duration::from_millis(limits.idle_timeout_ms)).await;
                Waited::Idle
            }),
            async {
                shutdown.wait().await;
                Waited::Shutdown
            },
        )
        .await;
        let head = match waited {
            Waited::Head(Ok(Some(head))) => head,
            Waited::Head(Ok(None)) | Waited::Idle | Waited::Shutdown => return Ok(()),
            Waited::Head(Err(error)) => {
                if matches!(error, HttpError::Io(_)) {
                    return Err(error);
                }
                respond(&mut connection, error_response(&error, Uuid::now_v7()), true).await?;
                return Ok(());
            }
        };
        let body = match connection.read_body(head.content_length(), limits.max_message_bytes).await {
            Ok(body) => body,
            Err(error) => {
                if matches!(error, HttpError::Io(_)) {
                    return Err(error);
                }
                respond(&mut connection, error_response(&error, request_id_of(&head)), true).await?;
                return Ok(());
            }
        };
        let response = gateway.handle(&head, &body).await;
        let close = !head.is_keep_alive() || shutdown.is_triggered();
        respond(&mut connection, response, close).await?;
        if close {
            return Ok(());
        }
    }
}

fn request_id_of(head: &RequestHead) -> Uuid {
    metadata::find(head.headers(), metadata::REQUEST_ID).and_then(|value| Uuid::parse_str(value.as_str()).ok()).unwrap_or_else(Uuid::now_v7)
}

fn error_response(error: &HttpError, request_id: Uuid) -> HttpResponse {
    HttpResponse::from_error(error.status(), error.to_wire(), request_id)
}

async fn respond<S>(connection: &mut Buffered<S>, response: HttpResponse, close: bool) -> Result<(), HttpError>
where
    S: AsyncWrite + Unpin,
{
    let (mut head, body) = response.into_parts();
    if close {
        head.close();
    }
    connection.write(&head.encode()).await?;
    connection.write(&body).await?;
    connection.flush().await
}

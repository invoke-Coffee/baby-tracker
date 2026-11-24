//! Live updates: Postgres LISTEN/NOTIFY to a broadcast channel to SSE clients.

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
};
use futures_util::{Stream, StreamExt};
use sqlx::{PgPool, postgres::PgListener};
use tokio::sync::broadcast;
use tokio_stream::wrappers::{BroadcastStream, errors::BroadcastStreamRecvError};

use crate::AppState;

pub type Bus = broadcast::Sender<Arc<str>>;

/// Sent when events may have been missed; clients refetch everything visible.
pub const RESYNC: &str = r#"{"type":"resync"}"#;

pub fn bus() -> Bus {
    broadcast::channel(256).0
}

/// Forward `changes` notifications to the bus, reconnecting forever.
pub fn spawn_listener(pool: PgPool, bus: Bus) {
    tokio::spawn(async move {
        loop {
            match PgListener::connect_with(&pool).await {
                Ok(mut l) => {
                    if let Err(e) = l.listen("changes").await {
                        tracing::warn!(error = %e, "LISTEN failed");
                    } else {
                        tracing::info!("listening for changes");
                        // After a (re)connect, anything sent meanwhile is lost.
                        let _ = bus.send(RESYNC.into());
                        loop {
                            match l.try_recv().await {
                                Ok(Some(n)) => {
                                    let _ = bus.send(n.payload().into());
                                }
                                Ok(None) => {
                                    tracing::warn!("listener connection lost; reconnected");
                                    let _ = bus.send(RESYNC.into());
                                }
                                Err(e) => {
                                    tracing::warn!(error = %e, "listener error");
                                    break;
                                }
                            }
                        }
                    }
                }
                Err(e) => tracing::warn!(error = %e, "listener connect failed"),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// Server-sent events: one `data:` line of JSON per change, e.g.
/// `{"type":"diaper.created","child_id":"…","id":"…"}`, and
/// `{"type":"resync"}` when the client should refetch everything it shows.
#[utoipa::path(operation_id = "events_stream", get, path = "/api/v1/events", security(("session" = [])), responses(
    (status = 200, content_type = "text/event-stream", description = "Change events"),
))]
pub async fn stream(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events.subscribe();
    let hello =
        futures_util::stream::once(async { Ok(Event::default().data(r#"{"type":"hello"}"#)) });
    let changes = BroadcastStream::new(rx).map(|m| {
        Ok(match m {
            Ok(payload) => Event::default().data(payload.as_ref()),
            Err(BroadcastStreamRecvError::Lagged(_)) => Event::default().data(RESYNC),
        })
    });
    Sse::new(hello.chain(changes)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

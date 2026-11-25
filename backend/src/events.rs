//! Live updates: Postgres LISTEN/NOTIFY to a broadcast channel to SSE clients.

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Extension,
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
};
use futures_util::{Stream, StreamExt, future::ready};
use sqlx::{PgPool, postgres::PgListener};
use tokio::sync::broadcast;
use tokio_stream::wrappers::{BroadcastStream, IntervalStream, errors::BroadcastStreamRecvError};

use crate::{AppState, auth::CurrentUser};

pub type Bus = broadcast::Sender<Arc<str>>;

/// Sent when events may have been missed; clients refetch everything visible.
pub const RESYNC: &str = r#"{"type":"resync"}"#;

/// From the `sessions_changed` trigger: some session ended. Not forwarded;
/// each stream checks its own session.
pub const SESSIONS_CHANGED: &str = r#"{"type":"sessions.changed"}"#;

/// How often a stream checks that its session hasn't simply expired.
const SESSION_CHECK: Duration = Duration::from_secs(60);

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
    Extension(me): Extension<CurrentUser>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    enum In {
        Bus(Result<Arc<str>, BroadcastStreamRecvError>),
        Check,
    }
    enum Out {
        Send(Event),
        Skip,
        End,
    }
    let (pool, sid) = (state.pool.clone(), Arc::<str>::from(me.session_id));
    let bus = BroadcastStream::new(state.events.subscribe()).map(In::Bus);
    let mut every = tokio::time::interval(SESSION_CHECK);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let checks = IntervalStream::new(every).skip(1).map(|_| In::Check);
    let hello =
        futures_util::stream::once(async { Ok(Event::default().data(r#"{"type":"hello"}"#)) });
    let changes = futures_util::stream::select(bus, checks)
        .then(move |m| {
            let (pool, sid) = (pool.clone(), sid.clone());
            async move {
                match m {
                    In::Bus(Ok(p)) if p.as_ref() == SESSIONS_CHANGED => {
                        if live(&pool, &sid).await {
                            Out::Skip
                        } else {
                            Out::End
                        }
                    }
                    In::Check => {
                        if live(&pool, &sid).await {
                            Out::Skip
                        } else {
                            Out::End
                        }
                    }
                    In::Bus(Ok(p)) => Out::Send(Event::default().data(p.as_ref())),
                    // Missed messages may include a session change: check too.
                    In::Bus(Err(BroadcastStreamRecvError::Lagged(_))) => {
                        if live(&pool, &sid).await {
                            Out::Send(Event::default().data(RESYNC))
                        } else {
                            Out::End
                        }
                    }
                }
            }
        })
        .take_while(|o| ready(!matches!(o, Out::End)))
        .filter_map(|o| {
            ready(match o {
                Out::Send(e) => Some(Ok(e)),
                _ => None,
            })
        });
    Sse::new(hello.chain(changes)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

/// Whether the session still exists and hasn't expired. A database error
/// counts as live: a blip shouldn't drop everyone's stream.
async fn live(pool: &PgPool, sid: &str) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sessions WHERE id = $1 AND expires_at > now())",
    )
    .bind(sid)
    .fetch_one(pool)
    .await
    .unwrap_or(true)
}

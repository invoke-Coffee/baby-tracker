use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use uuid::Uuid;

use super::{
    children::get_child,
    page::{Page, PageQuery, next_cursor},
    record::{self, clean_note, clean_note_change, not_future},
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts, present,
        sleeps::{Sleep, SleepKind},
    },
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ChildQuery {
    pub child_id: Uuid,
}

/// A finished (or backdated) sleep.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateSleep {
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    pub started_at: Ts,
    pub ended_at: Ts,
    /// Tag by hand; leave out to tag from the night window.
    pub kind: Option<SleepKind>,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct StartSleep {
    /// Client id, so a queued start can be resent safely.
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    /// Defaults to now ("fell asleep 10 minutes ago").
    pub started_at: Option<Ts>,
}

#[derive(Deserialize, utoipa::ToSchema, Default)]
pub struct StopTimer {
    /// Defaults to now ("woke 10 minutes ago").
    pub ended_at: Option<Ts>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateSleep {
    pub updated_at: Ts,
    pub started_at: Option<Ts>,
    pub ended_at: Option<Ts>,
    /// A tag sets it by hand; `null` goes back to the automatic tag.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<SleepKind>)]
    pub kind: Option<Option<SleepKind>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

/// A child's sleeps, newest first.
#[utoipa::path(operation_id = "sleeps_list", get, path = "/api/v1/sleeps", params(ChildQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Sleep>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(c): Query<ChildQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Sleep>>, AppError> {
    let limit = q.limit();
    let items = db::generic::page::<Sleep>(
        &state.pool,
        Some(c.child_id),
        q.from,
        q.to,
        q.before()?,
        limit,
    )
    .await?;
    let next_cursor = next_cursor(&items, limit, |s| (s.started_at, s.id));
    Ok(Json(Page { items, next_cursor }))
}

async fn insert(
    state: &AppState,
    me: &CurrentUser,
    n: db::sleeps::New,
) -> Result<(StatusCode, Json<Sleep>), AppError> {
    get_child(state, n.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let settings = db::settings::get(&state.pool).await?;
    let child = n.child_id;
    let mut tx = state.pool.begin().await?;
    let res = db::sleeps::create(&mut tx, me.user.id, &settings, n).await?;
    record::created(
        tx,
        res,
        |s| s.child_id == child,
        || db::sleeps::running(&state.pool, child),
    )
    .await
}

/// Log a finished sleep.
#[utoipa::path(operation_id = "sleeps_create", post, path = "/api/v1/sleeps", request_body = CreateSleep, security(("session" = [])), responses(
    (status = 201, body = Sleep), (status = 200, body = Sleep, description = "Already created with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateSleep>,
) -> Result<(StatusCode, Json<Sleep>), AppError> {
    let started_at = not_future("started_at", b.started_at)?;
    let ended_at = not_future("ended_at", b.ended_at)?;
    if ended_at < started_at {
        return Err(invalid("ended_at", "can't be before the start"));
    }
    let n = db::sleeps::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: b.child_id,
        started_at,
        ended_at: Some(ended_at),
        kind: b.kind,
        note: clean_note(b.note)?,
    };
    insert(&state, &me, n).await
}

/// Start the sleep timer. If one is running: `409 timer_already_running`
/// with the running sleep in `details.running`.
#[utoipa::path(operation_id = "sleeps_start", post, path = "/api/v1/sleeps/start", request_body = StartSleep, security(("session" = [])), responses(
    (status = 201, body = Sleep), (status = 200, body = Sleep, description = "Already started with this id"),
    (status = 409, body = ErrorBody, description = "timer_already_running, with details.running"),
    (status = 422, body = ErrorBody)))]
pub async fn start(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<StartSleep>,
) -> Result<(StatusCode, Json<Sleep>), AppError> {
    let n = db::sleeps::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: b.child_id,
        started_at: not_future("started_at", b.started_at.unwrap_or_else(Ts::now))?,
        ended_at: None,
        kind: None,
        note: None,
    };
    insert(&state, &me, n).await
}

/// Stop the sleep timer. Stopping a finished sleep returns it unchanged.
#[utoipa::path(operation_id = "sleeps_stop", post, path = "/api/v1/sleeps/{id}/stop", params(("id" = Uuid, Path)), request_body = StopTimer,
    security(("session" = [])), responses((status = 200, body = Sleep), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn stop(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<StopTimer>,
) -> Result<Json<Sleep>, AppError> {
    let ended_at = not_future("ended_at", b.ended_at.unwrap_or_else(Ts::now))?;
    let mut tx = state.pool.begin().await?;
    let s = record::stopped(db::sleeps::stop(&mut tx, me.user.id, id, ended_at).await?)?;
    tx.commit().await?;
    Ok(Json(s))
}

/// Edit a sleep's times, tag or note.
#[utoipa::path(operation_id = "sleeps_update", patch, path = "/api/v1/sleeps/{id}", params(("id" = Uuid, Path)), request_body = UpdateSleep,
    security(("session" = [])), responses((status = 200, body = Sleep), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateSleep>,
) -> Result<Json<Sleep>, AppError> {
    let changes = db::sleeps::Changes {
        started_at: b
            .started_at
            .map(|t| not_future("started_at", t))
            .transpose()?,
        ended_at: b.ended_at.map(|t| not_future("ended_at", t)).transpose()?,
        kind: b.kind,
        note: clean_note_change(b.note)?,
    };
    let settings = db::settings::get(&state.pool).await?;
    let mut tx = state.pool.begin().await?;
    let s = record::edited(
        db::sleeps::update(&mut tx, me.user.id, &settings, id, b.updated_at, changes).await?,
    )?;
    tx.commit().await?;
    Ok(Json(s))
}

#[utoipa::path(operation_id = "sleeps_delete", delete, path = "/api/v1/sleeps/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Sleep>(&state, &me, id).await
}

#[utoipa::path(operation_id = "sleeps_restore", post, path = "/api/v1/sleeps/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Sleep), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Sleep>, AppError> {
    record::restore::<Sleep>(&state, &me, id).await
}

#[utoipa::path(operation_id = "sleeps_get", get, path = "/api/v1/sleeps/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Sleep), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Sleep>, AppError> {
    record::fetch::<Sleep>(&state, id).await
}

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
    sleeps::{ChildQuery, StopTimer},
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        feeds::{Acted, Action, Feed, FeedKind, MilkType},
        present,
    },
    domain::feeding::{self, Refused, Segment, Side},
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

/// A finished feed: a bottle, or a breast feed logged afterwards.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateFeed {
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    pub kind: FeedKind,
    /// Defaults to now for a bottle; required for a breast feed.
    pub started_at: Option<Ts>,
    /// A bottle defaults to its start. Required for a breast feed.
    pub ended_at: Option<Ts>,
    /// Breast: the sides fed, in order. Or give `side` for one side throughout.
    pub segments: Option<Vec<Segment>>,
    pub side: Option<Side>,
    /// Bottle: breast milk prepared. Give it and/or `formula_ml`, or else
    /// `amount_ml` with `milk_type` for a bottle of one kind.
    pub breast_milk_ml: Option<i32>,
    /// Bottle: formula prepared.
    pub formula_ml: Option<i32>,
    /// Bottle of one kind: the amount prepared.
    pub amount_ml: Option<i32>,
    /// Bottle of one kind: `breast_milk` or `formula`.
    pub milk_type: Option<MilkType>,
    /// Bottle: what wasn't drunk, of both kinds together.
    pub leftover_ml: Option<i32>,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct StartFeed {
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    pub side: Side,
    pub started_at: Option<Ts>,
}

#[derive(Deserialize, utoipa::ToSchema, Default)]
pub struct FeedAt {
    /// Defaults to now.
    pub at: Option<Ts>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ResumeFeed {
    pub side: Side,
    pub at: Option<Ts>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateFeed {
    pub updated_at: Ts,
    pub started_at: Option<Ts>,
    pub ended_at: Option<Ts>,
    /// Breast, once stopped: replaces the sides.
    pub segments: Option<Vec<Segment>>,
    /// Bottle: the breast milk and formula prepared; either alone keeps the other.
    pub breast_milk_ml: Option<i32>,
    pub formula_ml: Option<i32>,
    /// Bottle of one kind: the total, or switch it all to `milk_type`. A mixed
    /// bottle takes `breast_milk_ml` and `formula_ml` instead.
    pub amount_ml: Option<i32>,
    pub milk_type: Option<MilkType>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    pub leftover_ml: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

/// A child's feeds, newest first.
#[utoipa::path(operation_id = "feeds_list", get, path = "/api/v1/feeds", params(ChildQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Feed>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(c): Query<ChildQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Feed>>, AppError> {
    let limit = q.limit();
    let items = db::generic::page::<Feed>(
        &state.pool,
        Some(c.child_id),
        q.from,
        q.to,
        q.before()?,
        limit,
    )
    .await?;
    let next_cursor = next_cursor(&items, limit, |f| (f.started_at, f.id));
    Ok(Json(Page { items, next_cursor }))
}

async fn insert(
    state: &AppState,
    me: &CurrentUser,
    n: db::feeds::New,
) -> Result<(StatusCode, Json<Feed>), AppError> {
    get_child(state, n.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let child = n.child_id;
    let mut tx = state.pool.begin().await?;
    let res = db::feeds::create(&mut tx, me.user.id, n).await?;
    record::created(
        tx,
        res,
        |f| f.child_id == child,
        || db::feeds::running(&state.pool, child),
    )
    .await
}

/// Log a finished feed: a bottle, or a past breast feed.
#[utoipa::path(operation_id = "feeds_create", post, path = "/api/v1/feeds", request_body = CreateFeed, security(("session" = [])), responses(
    (status = 201, body = Feed), (status = 200, body = Feed, description = "Already created with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateFeed>,
) -> Result<(StatusCode, Json<Feed>), AppError> {
    let note = clean_note(b.note)?;
    let id = b.id.unwrap_or_else(Uuid::new_v4);
    let n = match b.kind {
        FeedKind::Bottle => {
            if b.segments.as_ref().is_some_and(|s| !s.is_empty()) || b.side.is_some() {
                return Err(invalid("segments", "a bottle has no sides"));
            }
            let parts =
                db::feeds::bottle_parts(b.amount_ml, b.milk_type, b.breast_milk_ml, b.formula_ml)
                    .map_err(|(f, m)| invalid(f, m))?;
            db::feeds::check_bottle(parts, b.leftover_ml).map_err(|(f, m)| invalid(f, m))?;
            let started_at = not_future("started_at", b.started_at.unwrap_or_else(Ts::now))?;
            let ended_at = not_future("ended_at", b.ended_at.unwrap_or(started_at))?;
            if ended_at < started_at {
                return Err(invalid("ended_at", "can't be before the start"));
            }
            db::feeds::New {
                id,
                child_id: b.child_id,
                kind: FeedKind::Bottle,
                started_at,
                ended_at: Some(ended_at),
                segments: vec![],
                parts: Some(parts),
                leftover_ml: b.leftover_ml,
                note,
            }
        }
        FeedKind::Breast => {
            if b.amount_ml.is_some()
                || b.leftover_ml.is_some()
                || b.milk_type.is_some()
                || b.breast_milk_ml.is_some()
                || b.formula_ml.is_some()
            {
                return Err(invalid("amount_ml", "only bottles have amounts"));
            }
            let started_at = not_future(
                "started_at",
                b.started_at
                    .ok_or_else(|| invalid("started_at", "required for a past breast feed"))?,
            )?;
            let ended_at = not_future(
                "ended_at",
                b.ended_at.ok_or_else(|| {
                    invalid(
                        "ended_at",
                        "required for a past breast feed; use start for a timer",
                    )
                })?,
            )?;
            if ended_at < started_at {
                return Err(invalid("ended_at", "can't be before the start"));
            }
            let segments = match (b.segments, b.side) {
                (Some(_), Some(_)) => {
                    return Err(invalid("side", "give segments or side, not both"));
                }
                (Some(s), None) => s,
                (None, Some(side)) => vec![Segment {
                    side,
                    started_at,
                    ended_at: Some(ended_at),
                }],
                (None, None) => vec![],
            };
            feeding::valid(&segments, started_at, Some(ended_at))
                .map_err(|m| invalid("segments", m))?;
            db::feeds::New {
                id,
                child_id: b.child_id,
                kind: FeedKind::Breast,
                started_at,
                ended_at: Some(ended_at),
                segments,
                parts: None,
                leftover_ml: None,
                note,
            }
        }
    };
    insert(&state, &me, n).await
}

/// Start a breast feed on a side. If one is running: `409 timer_already_running`.
#[utoipa::path(operation_id = "feeds_start", post, path = "/api/v1/feeds/start", request_body = StartFeed, security(("session" = [])), responses(
    (status = 201, body = Feed), (status = 200, body = Feed, description = "Already started with this id"),
    (status = 409, body = ErrorBody, description = "timer_already_running, with details.running"),
    (status = 422, body = ErrorBody)))]
pub async fn start(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<StartFeed>,
) -> Result<(StatusCode, Json<Feed>), AppError> {
    let started_at = not_future("started_at", b.started_at.unwrap_or_else(Ts::now))?;
    let n = db::feeds::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: b.child_id,
        kind: FeedKind::Breast,
        started_at,
        ended_at: None,
        segments: vec![Segment {
            side: b.side,
            started_at,
            ended_at: None,
        }],
        parts: None,
        leftover_ml: None,
        note: None,
    };
    insert(&state, &me, n).await
}

async fn act(state: &AppState, id: Uuid, action: Action) -> Result<Json<Feed>, AppError> {
    let mut tx = state.pool.begin().await?;
    match db::feeds::act(&mut tx, id, action).await? {
        Acted::Done(f) => {
            tx.commit().await?;
            Ok(Json(f))
        }
        Acted::NotFound => Err(AppError::NotFound),
        Acted::NotRunning(_) => Err(AppError::Conflict {
            code: "timer_not_running",
            message: "this feed has already stopped",
        }),
        Acted::Refused(Refused::TooEarly) => {
            Err(invalid("at", "earlier than the feed's last change"))
        }
        Acted::Refused(Refused::NoSide) => {
            Err(invalid("side", "nothing to switch from; resume on a side"))
        }
    }
}

fn at(t: Option<Ts>, field: &str) -> Result<Ts, AppError> {
    not_future(field, t.unwrap_or_else(Ts::now))
}

/// Switch sides: closes the current side and opens the other.
#[utoipa::path(operation_id = "feeds_switch", post, path = "/api/v1/feeds/{id}/switch", params(("id" = Uuid, Path)), request_body = FeedAt,
    security(("session" = [])), responses((status = 200, body = Feed), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn switch(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<FeedAt>,
) -> Result<Json<Feed>, AppError> {
    act(&state, id, Action::Switch(at(b.at, "at")?)).await
}

/// Pause (burping, a break): closes the current side.
#[utoipa::path(operation_id = "feeds_pause", post, path = "/api/v1/feeds/{id}/pause", params(("id" = Uuid, Path)), request_body = FeedAt,
    security(("session" = [])), responses((status = 200, body = Feed), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn pause(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<FeedAt>,
) -> Result<Json<Feed>, AppError> {
    act(&state, id, Action::Pause(at(b.at, "at")?)).await
}

/// Resume on a side after a pause.
#[utoipa::path(operation_id = "feeds_resume", post, path = "/api/v1/feeds/{id}/resume", params(("id" = Uuid, Path)), request_body = ResumeFeed,
    security(("session" = [])), responses((status = 200, body = Feed), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn resume(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<ResumeFeed>,
) -> Result<Json<Feed>, AppError> {
    act(&state, id, Action::Resume(b.side, at(b.at, "at")?)).await
}

/// Stop the feed. Stopping a finished feed returns it unchanged.
#[utoipa::path(operation_id = "feeds_stop", post, path = "/api/v1/feeds/{id}/stop", params(("id" = Uuid, Path)), request_body = StopTimer,
    security(("session" = [])), responses((status = 200, body = Feed), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn stop(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<StopTimer>,
) -> Result<Json<Feed>, AppError> {
    act(&state, id, Action::Stop(at(b.ended_at, "ended_at")?)).await
}

/// Edit a feed.
#[utoipa::path(operation_id = "feeds_update", patch, path = "/api/v1/feeds/{id}", params(("id" = Uuid, Path)), request_body = UpdateFeed,
    security(("session" = [])), responses((status = 200, body = Feed), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateFeed>,
) -> Result<Json<Feed>, AppError> {
    let changes = db::feeds::Changes {
        started_at: b
            .started_at
            .map(|t| not_future("started_at", t))
            .transpose()?,
        ended_at: b.ended_at.map(|t| not_future("ended_at", t)).transpose()?,
        segments: b.segments,
        amount_ml: b.amount_ml,
        milk_type: b.milk_type,
        breast_milk_ml: b.breast_milk_ml,
        formula_ml: b.formula_ml,
        leftover_ml: b.leftover_ml,
        note: clean_note_change(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let f =
        record::edited(db::feeds::update(&mut tx, me.user.id, id, b.updated_at, changes).await?)?;
    tx.commit().await?;
    Ok(Json(f))
}

#[utoipa::path(operation_id = "feeds_delete", delete, path = "/api/v1/feeds/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Feed>(&state, &me, id).await
}

#[utoipa::path(operation_id = "feeds_restore", post, path = "/api/v1/feeds/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Feed), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Feed>, AppError> {
    record::restore::<Feed>(&state, &me, id).await
}

#[utoipa::path(operation_id = "feeds_get", get, path = "/api/v1/feeds/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Feed), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Feed>, AppError> {
    record::fetch::<Feed>(&state, id).await
}

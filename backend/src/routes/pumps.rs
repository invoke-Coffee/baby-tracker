use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use uuid::Uuid;

use super::{
    page::{Page, PageQuery, next_cursor},
    record::{self, clean_note, clean_note_change, not_future},
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts, present,
        pumps::{Amounts, Pump},
    },
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

/// A finished session. Amounts: `left_ml` and `right_ml`, or `total_ml`.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreatePump {
    pub id: Option<Uuid>,
    pub started_at: Ts,
    pub ended_at: Ts,
    pub left_ml: Option<i32>,
    pub right_ml: Option<i32>,
    pub total_ml: Option<i32>,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct StartPump {
    pub id: Option<Uuid>,
    pub started_at: Option<Ts>,
}

#[derive(Deserialize, utoipa::ToSchema, Default)]
pub struct StopPump {
    pub ended_at: Option<Ts>,
    pub left_ml: Option<i32>,
    pub right_ml: Option<i32>,
    pub total_ml: Option<i32>,
}

/// If any of the three amounts is present, all three are replaced (absent
/// ones become empty).
#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdatePump {
    pub updated_at: Ts,
    pub started_at: Option<Ts>,
    pub ended_at: Option<Ts>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    pub left_ml: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    pub right_ml: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    pub total_ml: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

fn amounts(
    left_ml: Option<i32>,
    right_ml: Option<i32>,
    total_ml: Option<i32>,
) -> Result<Amounts, AppError> {
    let a = Amounts {
        left_ml,
        right_ml,
        total_ml,
    };
    a.check().map_err(|(f, m)| invalid(f, m))?;
    Ok(a)
}

/// The household's pump sessions, newest first.
#[utoipa::path(operation_id = "pumps_list", get, path = "/api/v1/pumps", params(PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Pump>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Pump>>, AppError> {
    let limit = q.limit();
    let items =
        db::generic::page::<Pump>(&state.pool, None, q.from, q.to, q.before()?, limit).await?;
    let next_cursor = next_cursor(&items, limit, |p| (p.started_at, p.id));
    Ok(Json(Page { items, next_cursor }))
}

async fn insert(
    state: &AppState,
    me: &CurrentUser,
    n: db::pumps::New,
) -> Result<(StatusCode, Json<Pump>), AppError> {
    let user = me.user.id;
    let mut tx = state.pool.begin().await?;
    let res = db::pumps::create(&mut tx, user, n).await?;
    record::created(
        tx,
        res,
        |_| true,
        || db::pumps::running_for(&state.pool, user),
    )
    .await
}

/// Log a finished pump session.
#[utoipa::path(operation_id = "pumps_create", post, path = "/api/v1/pumps", request_body = CreatePump, security(("session" = [])), responses(
    (status = 201, body = Pump), (status = 200, body = Pump, description = "Already created with this id"), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreatePump>,
) -> Result<(StatusCode, Json<Pump>), AppError> {
    let started_at = not_future("started_at", b.started_at)?;
    let ended_at = not_future("ended_at", b.ended_at)?;
    if ended_at < started_at {
        return Err(invalid("ended_at", "can't be before the start"));
    }
    let n = db::pumps::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        started_at,
        ended_at: Some(ended_at),
        amounts: amounts(b.left_ml, b.right_ml, b.total_ml)?,
        note: clean_note(b.note)?,
    };
    insert(&state, &me, n).await
}

/// Start your pump timer (one per person). If yours is running: `409 timer_already_running`.
#[utoipa::path(operation_id = "pumps_start", post, path = "/api/v1/pumps/start", request_body = StartPump, security(("session" = [])), responses(
    (status = 201, body = Pump), (status = 200, body = Pump, description = "Already started with this id"),
    (status = 409, body = ErrorBody, description = "timer_already_running, with details.running"), (status = 422, body = ErrorBody)))]
pub async fn start(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<StartPump>,
) -> Result<(StatusCode, Json<Pump>), AppError> {
    let n = db::pumps::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        started_at: not_future("started_at", b.started_at.unwrap_or_else(Ts::now))?,
        ended_at: None,
        amounts: Amounts::default(),
        note: None,
    };
    insert(&state, &me, n).await
}

/// Stop a pump timer, with the amounts if known.
#[utoipa::path(operation_id = "pumps_stop", post, path = "/api/v1/pumps/{id}/stop", params(("id" = Uuid, Path)), request_body = StopPump,
    security(("session" = [])), responses((status = 200, body = Pump), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn stop(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<StopPump>,
) -> Result<Json<Pump>, AppError> {
    let ended_at = not_future("ended_at", b.ended_at.unwrap_or_else(Ts::now))?;
    let a = amounts(b.left_ml, b.right_ml, b.total_ml)?;
    let mut tx = state.pool.begin().await?;
    let p = record::stopped(db::pumps::stop(&mut tx, id, ended_at, a).await?)?;
    tx.commit().await?;
    Ok(Json(p))
}

/// Edit a pump session.
#[utoipa::path(operation_id = "pumps_update", patch, path = "/api/v1/pumps/{id}", params(("id" = Uuid, Path)), request_body = UpdatePump,
    security(("session" = [])), responses((status = 200, body = Pump), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdatePump>,
) -> Result<Json<Pump>, AppError> {
    let any = b.left_ml.is_some() || b.right_ml.is_some() || b.total_ml.is_some();
    let changes = db::pumps::Changes {
        started_at: b
            .started_at
            .map(|t| not_future("started_at", t))
            .transpose()?,
        ended_at: b.ended_at.map(|t| not_future("ended_at", t)).transpose()?,
        amounts: if any {
            Some(amounts(
                b.left_ml.flatten(),
                b.right_ml.flatten(),
                b.total_ml.flatten(),
            )?)
        } else {
            None
        },
        note: clean_note_change(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let p =
        record::edited(db::pumps::update(&mut tx, me.user.id, id, b.updated_at, changes).await?)?;
    tx.commit().await?;
    Ok(Json(p))
}

#[utoipa::path(operation_id = "pumps_delete", delete, path = "/api/v1/pumps/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Pump>(&state, &me, id).await
}

#[utoipa::path(operation_id = "pumps_restore", post, path = "/api/v1/pumps/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Pump), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Pump>, AppError> {
    record::restore::<Pump>(&state, &me, id).await
}

#[utoipa::path(operation_id = "pumps_get", get, path = "/api/v1/pumps/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Pump), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Pump>, AppError> {
    record::fetch::<Pump>(&state, id).await
}

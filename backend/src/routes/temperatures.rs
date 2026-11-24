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
    sleeps::ChildQuery,
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts, present,
        temperatures::{Method, RANGE_CC, Temperature},
    },
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateTemperature {
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    /// Defaults to now.
    pub taken_at: Option<Ts>,
    /// Hundredths of a degree Celsius, 3000 to 4500 (37.5 °C is 3750).
    pub temp_cc: i32,
    pub method: Method,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateTemperature {
    pub updated_at: Ts,
    pub taken_at: Option<Ts>,
    pub temp_cc: Option<i32>,
    pub method: Option<Method>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

fn check(cc: i32) -> Result<i32, AppError> {
    if RANGE_CC.contains(&cc) {
        Ok(cc)
    } else {
        Err(invalid("temp_cc", "between 30 and 45 °C"))
    }
}

#[utoipa::path(operation_id = "temperatures_list", get, path = "/api/v1/temperatures", params(ChildQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Temperature>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(c): Query<ChildQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Temperature>>, AppError> {
    let limit = q.limit();
    let items = db::generic::page::<Temperature>(
        &state.pool,
        Some(c.child_id),
        q.from,
        q.to,
        q.before()?,
        limit,
    )
    .await?;
    let next_cursor = next_cursor(&items, limit, |t| (t.taken_at, t.id));
    Ok(Json(Page { items, next_cursor }))
}

#[utoipa::path(operation_id = "temperatures_create", post, path = "/api/v1/temperatures", request_body = CreateTemperature, security(("session" = [])), responses(
    (status = 201, body = Temperature), (status = 200, body = Temperature, description = "Already logged with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateTemperature>,
) -> Result<(StatusCode, Json<Temperature>), AppError> {
    get_child(&state, b.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let n = db::temperatures::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: b.child_id,
        taken_at: not_future("taken_at", b.taken_at.unwrap_or_else(Ts::now))?,
        temp_cc: check(b.temp_cc)?,
        method: b.method,
        note: clean_note(b.note)?,
    };
    let child = n.child_id;
    let mut tx = state.pool.begin().await?;
    let res = db::temperatures::create(&mut tx, me.user.id, n).await?;
    record::created(tx, res, |t| t.child_id == child, || async { Ok(None) }).await
}

#[utoipa::path(operation_id = "temperatures_get", get, path = "/api/v1/temperatures/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Temperature), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Temperature>, AppError> {
    record::fetch::<Temperature>(&state, id).await
}

#[utoipa::path(operation_id = "temperatures_update", patch, path = "/api/v1/temperatures/{id}", params(("id" = Uuid, Path)), request_body = UpdateTemperature,
    security(("session" = [])), responses((status = 200, body = Temperature), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateTemperature>,
) -> Result<Json<Temperature>, AppError> {
    let c = db::temperatures::Changes {
        taken_at: b.taken_at.map(|t| not_future("taken_at", t)).transpose()?,
        temp_cc: b.temp_cc.map(check).transpose()?,
        method: b.method,
        note: clean_note_change(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let t =
        record::edited(db::temperatures::update(&mut tx, me.user.id, id, b.updated_at, c).await?)?;
    tx.commit().await?;
    Ok(Json(t))
}

#[utoipa::path(operation_id = "temperatures_delete", delete, path = "/api/v1/temperatures/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Temperature>(&state, &me, id).await
}

#[utoipa::path(operation_id = "temperatures_restore", post, path = "/api/v1/temperatures/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Temperature), (status = 404, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Temperature>, AppError> {
    record::restore::<Temperature>(&state, &me, id).await
}

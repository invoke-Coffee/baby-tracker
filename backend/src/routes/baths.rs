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
    db::{self, Ts, baths::Bath, present},
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateBath {
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    /// Defaults to now.
    pub bathed_at: Option<Ts>,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateBath {
    pub updated_at: Ts,
    pub bathed_at: Option<Ts>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

#[utoipa::path(operation_id = "baths_list", get, path = "/api/v1/baths", params(ChildQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Bath>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(c): Query<ChildQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Bath>>, AppError> {
    let limit = q.limit();
    let items = db::generic::page::<Bath>(
        &state.pool,
        Some(c.child_id),
        q.from,
        q.to,
        q.before()?,
        limit,
    )
    .await?;
    let next_cursor = next_cursor(&items, limit, |b| (b.bathed_at, b.id));
    Ok(Json(Page { items, next_cursor }))
}

#[utoipa::path(operation_id = "baths_create", post, path = "/api/v1/baths", request_body = CreateBath, security(("session" = [])), responses(
    (status = 201, body = Bath), (status = 200, body = Bath, description = "Already logged with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateBath>,
) -> Result<(StatusCode, Json<Bath>), AppError> {
    get_child(&state, b.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let n = db::baths::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: b.child_id,
        bathed_at: not_future("bathed_at", b.bathed_at.unwrap_or_else(Ts::now))?,
        note: clean_note(b.note)?,
    };
    let child = n.child_id;
    let mut tx = state.pool.begin().await?;
    let res = db::baths::create(&mut tx, me.user.id, n).await?;
    record::created(tx, res, |b| b.child_id == child, || async { Ok(None) }).await
}

#[utoipa::path(operation_id = "baths_get", get, path = "/api/v1/baths/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Bath), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Bath>, AppError> {
    record::fetch::<Bath>(&state, id).await
}

#[utoipa::path(operation_id = "baths_update", patch, path = "/api/v1/baths/{id}", params(("id" = Uuid, Path)), request_body = UpdateBath,
    security(("session" = [])), responses((status = 200, body = Bath), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateBath>,
) -> Result<Json<Bath>, AppError> {
    let c = db::baths::Changes {
        bathed_at: b
            .bathed_at
            .map(|t| not_future("bathed_at", t))
            .transpose()?,
        note: clean_note_change(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let x = record::edited(db::baths::update(&mut tx, me.user.id, id, b.updated_at, c).await?)?;
    tx.commit().await?;
    Ok(Json(x))
}

#[utoipa::path(operation_id = "baths_delete", delete, path = "/api/v1/baths/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Bath>(&state, &me, id).await
}

#[utoipa::path(operation_id = "baths_restore", post, path = "/api/v1/baths/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Bath), (status = 404, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Bath>, AppError> {
    record::restore::<Bath>(&state, &me, id).await
}

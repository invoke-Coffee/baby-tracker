use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::{
    children::get_child,
    page::{Page, PageQuery, next_cursor},
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        diapers::{Color, Consistency, Created, Diaper, Edit, Kind},
        present,
    },
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateDiaper {
    /// Client-generated id. Sending the same create again returns the stored
    /// record with 200 instead of a duplicate.
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    /// Defaults to now.
    pub at: Option<Ts>,
    pub kind: Kind,
    pub color: Option<Color>,
    pub consistency: Option<Consistency>,
    pub note: Option<String>,
}

/// Only the fields present change; `null` clears an optional one.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateDiaper {
    /// The `updated_at` you last saw. If the record changed since, the answer
    /// is `409 edit_conflict` with the current record in `details.current`.
    pub updated_at: Ts,
    pub at: Option<Ts>,
    pub kind: Option<Kind>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Color>)]
    pub color: Option<Option<Color>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Consistency>)]
    pub consistency: Option<Option<Consistency>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct DiaperQuery {
    pub child_id: Uuid,
}

fn check_at(at: Ts) -> Result<(), AppError> {
    // Phones' clocks drift a little; a few minutes ahead is fine.
    if at.0 > jiff::Timestamp::now() + jiff::SignedDuration::from_mins(5) {
        return Err(invalid("at", "can't be in the future"));
    }
    Ok(())
}

fn clean_note(n: Option<String>) -> Result<Option<String>, AppError> {
    let n = n.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    if n.as_ref().is_some_and(|s| s.chars().count() > 1000) {
        return Err(invalid("note", "up to 1000 characters"));
    }
    Ok(n)
}

/// A child's diaper changes, newest first.
#[utoipa::path(operation_id = "diapers_list", get, path = "/api/v1/diapers", params(DiaperQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Diaper>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(d): Query<DiaperQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Diaper>>, AppError> {
    let limit = q.limit();
    let items =
        db::diapers::page(&state.pool, d.child_id, q.from, q.to, q.before()?, limit).await?;
    let next_cursor = next_cursor(&items, limit, |d| (d.at, d.id));
    Ok(Json(Page { items, next_cursor }))
}

/// Log a diaper change.
#[utoipa::path(operation_id = "diapers_create", post, path = "/api/v1/diapers", request_body = CreateDiaper, security(("session" = [])), responses(
    (status = 201, body = Diaper, description = "Created"),
    (status = 200, body = Diaper, description = "Already created with this id"),
    (status = 409, body = ErrorBody, description = "id_conflict: the id belongs to another child"),
    (status = 422, body = ErrorBody),
))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateDiaper>,
) -> Result<(StatusCode, Json<Diaper>), AppError> {
    get_child(&state, b.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let at = b.at.unwrap_or_else(Ts::now);
    check_at(at)?;
    let note = clean_note(b.note)?;
    let new = db::diapers::New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: b.child_id,
        at,
        kind: b.kind,
        color: b.color,
        consistency: b.consistency,
        note,
    };
    let mut tx = state.pool.begin().await?;
    let created = db::diapers::create(&mut tx, me.user.id, new).await?;
    tx.commit().await?;
    match created {
        Created::New(d) => Ok((StatusCode::CREATED, Json(d))),
        Created::Existing(d) if d.child_id == b.child_id => Ok((StatusCode::OK, Json(d))),
        Created::Existing(_) => Err(AppError::Conflict {
            code: "id_conflict",
            message: "that id is already used",
        }),
    }
}

/// Edit a diaper change.
#[utoipa::path(operation_id = "diapers_update", patch, path = "/api/v1/diapers/{id}", params(("id" = Uuid, Path)), request_body = UpdateDiaper,
    security(("session" = [])), responses(
    (status = 200, body = Diaper),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"),
    (status = 422, body = ErrorBody),
))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateDiaper>,
) -> Result<Json<Diaper>, AppError> {
    if let Some(at) = b.at {
        check_at(at)?;
    }
    let note = match b.note {
        Some(n) => Some(clean_note(n)?),
        None => None,
    };
    let changes = db::diapers::Changes {
        at: b.at,
        kind: b.kind,
        color: b.color,
        consistency: b.consistency,
        note,
    };
    let mut tx = state.pool.begin().await?;
    let edit = db::diapers::update(&mut tx, me.user.id, id, b.updated_at, changes).await?;
    match edit {
        Edit::Done(d) => {
            tx.commit().await?;
            Ok(Json(d))
        }
        Edit::NotFound => Err(AppError::NotFound),
        Edit::Conflict(current) => Err(AppError::ConflictWith {
            code: "edit_conflict",
            message: "someone changed this entry; here is the current version",
            details: json!({ "current": current }),
        }),
    }
}

/// Delete (restorable for 30 days from Recently deleted).
#[utoipa::path(operation_id = "diapers_delete", delete, path = "/api/v1/diapers/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = state.pool.begin().await?;
    db::diapers::delete(&mut tx, me.user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Bring back a deleted diaper change.
#[utoipa::path(operation_id = "diapers_restore", post, path = "/api/v1/diapers/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Diaper), (status = 404, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Diaper>, AppError> {
    let mut tx = state.pool.begin().await?;
    let d = db::diapers::restore(&mut tx, me.user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(d))
}

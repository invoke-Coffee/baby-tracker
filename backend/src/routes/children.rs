use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        children::{Child, Sex},
        diapers::Diaper,
        present,
    },
    error::{AppError, ErrorBody, invalid},
    extract::{ApiJson, ClientIp},
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateChild {
    pub name: String,
    pub born_at: Ts,
    pub gestational_age_days: Option<i32>,
    pub sex: Sex,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateChild {
    pub name: Option<String>,
    pub born_at: Option<Ts>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    pub gestational_age_days: Option<Option<i32>>,
    pub sex: Option<Sex>,
}

fn check(name: Option<&str>, born_at: Option<Ts>, ga: Option<i32>) -> Result<(), AppError> {
    if let Some(n) = name
        && (n.trim().is_empty() || n.chars().count() > 100)
    {
        return Err(invalid("name", "1-100 characters"));
    }
    if let Some(b) = born_at
        && b > Ts::now()
    {
        return Err(invalid("born_at", "can't be in the future"));
    }
    if let Some(g) = ga
        && !(154..=315).contains(&g)
    {
        return Err(invalid("gestational_age_days", "between 22 and 45 weeks"));
    }
    Ok(())
}

pub async fn get_child(state: &AppState, id: Uuid) -> Result<Child, AppError> {
    db::children::get(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)
}

/// The household's children, oldest first.
#[utoipa::path(operation_id = "children_list", get, path = "/api/v1/children", security(("session" = [])), responses((status = 200, body = Vec<Child>)))]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<Child>>, AppError> {
    Ok(Json(db::children::list(&state.pool).await?))
}

/// Add a child (admins only).
#[utoipa::path(operation_id = "children_create", post, path = "/api/v1/children", request_body = CreateChild, security(("session" = [])), responses(
    (status = 201, body = Child), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    ApiJson(b): ApiJson<CreateChild>,
) -> Result<(StatusCode, Json<Child>), AppError> {
    me.require_admin()?;
    check(Some(&b.name), Some(b.born_at), b.gestational_age_days)?;
    let mut tx = state.pool.begin().await?;
    let child = db::children::create(
        &mut *tx,
        b.name.trim(),
        b.born_at,
        b.gestational_age_days,
        b.sex,
    )
    .await?;
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "child_created",
        json!({ "child_id": child.id }),
    )
    .await?;
    sqlx::query("SELECT pg_notify('changes', $1)")
        .bind(json!({ "type": "child.created", "child_id": child.id, "id": child.id }).to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(child)))
}

#[utoipa::path(operation_id = "children_get", get, path = "/api/v1/children/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Child), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Child>, AppError> {
    Ok(Json(get_child(&state, id).await?))
}

/// Edit a child (admins only).
#[utoipa::path(operation_id = "children_update", patch, path = "/api/v1/children/{id}", params(("id" = Uuid, Path)), request_body = UpdateChild,
    security(("session" = [])), responses((status = 200, body = Child), (status = 403, body = ErrorBody),
    (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateChild>,
) -> Result<Json<Child>, AppError> {
    me.require_admin()?;
    check(
        b.name.as_deref(),
        b.born_at,
        b.gestational_age_days.flatten(),
    )?;
    let mut tx = state.pool.begin().await?;
    let child = db::children::update(
        &mut *tx,
        id,
        b.name.as_deref().map(str::trim),
        b.born_at,
        b.gestational_age_days,
        b.sex,
    )
    .await?
    .ok_or(AppError::NotFound)?;
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "child_changed",
        json!({ "child_id": id }),
    )
    .await?;
    sqlx::query("SELECT pg_notify('changes', $1)")
        .bind(json!({ "type": "child.updated", "child_id": id, "id": id }).to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(child))
}

/// The home status strip. Grows with each record type.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Status {
    pub last_diaper: Option<Diaper>,
}

#[utoipa::path(operation_id = "children_status", get, path = "/api/v1/children/{id}/status", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Status), (status = 404, body = ErrorBody)))]
pub async fn status(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Status>, AppError> {
    get_child(&state, id).await?;
    Ok(Json(Status {
        last_diaper: db::diapers::latest(&state.pool, id).await?,
    }))
}

//! Appointments: visit hubs.

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    children::get_child,
    page::{Page, PageQuery, next_cursor},
    record,
    sleeps::ChildQuery,
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        appointments::{Appointment, Changes, Fields},
        documents::Document,
        generic::Record,
        measurements::Measurement,
        present,
        test_results::TestResult,
    },
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

/// A live appointment of this child, or 422 on `appointment_id`.
pub async fn check_appointment(state: &AppState, child: Uuid, id: Uuid) -> Result<(), AppError> {
    match db::generic::get::<Appointment>(&state.pool, id).await? {
        Some(a) if a.child_id == child && a.deleted_at.is_none() => Ok(()),
        _ => Err(invalid(
            "appointment_id",
            "no such appointment for this child",
        )),
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateAppointment {
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    pub visited_at: Ts,
    pub provider: Option<String>,
    pub reason: Option<String>,
    pub notes: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateAppointment {
    pub updated_at: Ts,
    pub visited_at: Option<Ts>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub provider: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub reason: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub notes: Option<Option<String>>,
}

fn text(field: &'static str, v: Option<String>, max: usize) -> Result<Option<String>, AppError> {
    let v = v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    if v.as_ref().is_some_and(|s| s.chars().count() > max) {
        return Err(invalid(field, "too long"));
    }
    Ok(v)
}

/// A child's visits, newest first.
#[utoipa::path(operation_id = "appointments_list", get, path = "/api/v1/appointments", params(ChildQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Appointment>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(c): Query<ChildQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Appointment>>, AppError> {
    let limit = q.limit();
    let items = db::generic::page::<Appointment>(
        &state.pool,
        Some(c.child_id),
        q.from,
        q.to,
        q.before()?,
        limit,
    )
    .await?;
    let next_cursor = next_cursor(&items, limit, |a| (a.visited_at, a.id));
    Ok(Json(Page { items, next_cursor }))
}

/// Log a visit (usually after it). Future times are fine: a visit can be logged ahead.
#[utoipa::path(operation_id = "appointments_create", post, path = "/api/v1/appointments", request_body = CreateAppointment, security(("session" = [])), responses(
    (status = 201, body = Appointment), (status = 200, body = Appointment, description = "Already created with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateAppointment>,
) -> Result<(StatusCode, Json<Appointment>), AppError> {
    let child = get_child(&state, b.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let f = Fields {
        visited_at: b.visited_at,
        provider: text("provider", b.provider, 200)?,
        reason: text("reason", b.reason, 200)?,
        notes: text("notes", b.notes, 10_000)?,
    };
    let mut tx = state.pool.begin().await?;
    let res = db::appointments::create(
        &mut tx,
        me.user.id,
        b.id.unwrap_or_else(Uuid::new_v4),
        child.id,
        f,
    )
    .await?;
    record::created(tx, res, |a| a.child_id == child.id, || async { Ok(None) }).await
}

/// A visit and everything recorded at it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Visit {
    pub appointment: Appointment,
    pub measurements: Vec<Measurement>,
    pub test_results: Vec<TestResult>,
    pub documents: Vec<Document>,
}

#[utoipa::path(operation_id = "appointments_get", get, path = "/api/v1/appointments/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Visit), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Visit>, AppError> {
    let appointment = db::generic::get::<Appointment>(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let measurements = db::measurements::for_appointment(&state.pool, id).await?;
    let test_results = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM test_results WHERE appointment_id = $1 AND deleted_at IS NULL ORDER BY taken_at",
        TestResult::COLS
    )))
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    let documents = db::documents::attached(&state.pool, Some(id), None).await?;
    Ok(Json(Visit {
        documents,
        appointment,
        measurements,
        test_results,
    }))
}

#[utoipa::path(operation_id = "appointments_update", patch, path = "/api/v1/appointments/{id}", params(("id" = Uuid, Path)), request_body = UpdateAppointment,
    security(("session" = [])), responses((status = 200, body = Appointment), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateAppointment>,
) -> Result<Json<Appointment>, AppError> {
    let c = Changes {
        visited_at: b.visited_at,
        provider: b.provider.map(|v| text("provider", v, 200)).transpose()?,
        reason: b.reason.map(|v| text("reason", v, 200)).transpose()?,
        notes: b.notes.map(|v| text("notes", v, 10_000)).transpose()?,
    };
    let mut tx = state.pool.begin().await?;
    let a =
        record::edited(db::appointments::update(&mut tx, me.user.id, id, b.updated_at, c).await?)?;
    tx.commit().await?;
    Ok(Json(a))
}

/// Delete a visit. Its measurements and results stay and keep pointing at
/// it, so restoring it brings the whole hub back.
#[utoipa::path(operation_id = "appointments_delete", delete, path = "/api/v1/appointments/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Appointment>(&state, &me, id).await
}

#[utoipa::path(operation_id = "appointments_restore", post, path = "/api/v1/appointments/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Appointment), (status = 404, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Appointment>, AppError> {
    record::restore::<Appointment>(&state, &me, id).await
}

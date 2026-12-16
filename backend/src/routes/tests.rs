//! Test types (shared) and a child's test results.

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use uuid::Uuid;

use super::{
    appointments::check_appointment,
    children::get_child,
    page::{Page, PageQuery, next_cursor},
    record::{self, clean_note, clean_note_change, not_future},
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts, present,
        test_results::{Changes, New, TestResult},
        test_types::{self as tt, ReadingIn, TestType},
    },
    domain::lab::{self, ValueIn},
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Deserialize, utoipa::IntoParams)]
pub struct TypeQuery {
    /// The archived ones instead of the current ones.
    #[serde(default)]
    pub archived: bool,
}

#[utoipa::path(operation_id = "test_types_list", get, path = "/api/v1/test-types", params(TypeQuery), security(("session" = [])),
    responses((status = 200, body = Vec<TestType>)))]
pub async fn list_types(
    State(state): State<AppState>,
    Query(q): Query<TypeQuery>,
) -> Result<Json<Vec<TestType>>, AppError> {
    Ok(Json(db::test_types::list(&state.pool, q.archived).await?))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateTestType {
    /// Lowercase letters, digits and `_`, e.g. `ferritin`.
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub readings: Vec<ReadingIn>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateTestType {
    pub updated_at: Ts,
    pub name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub description: Option<Option<String>>,
    pub archived: Option<bool>,
    /// The full list of readings, matched by key. A reading with results can
    /// be relabelled but not removed, and keeps its kind.
    pub readings: Option<Vec<ReadingIn>>,
}

fn check_readings(rs: &[ReadingIn]) -> Result<(), AppError> {
    if rs.is_empty() || rs.len() > 20 {
        return Err(invalid("readings", "1 to 20 readings"));
    }
    for (i, r) in rs.iter().enumerate() {
        if !tt::valid_key(&r.key) {
            return Err(invalid(
                "readings",
                "each key is lowercase letters, digits and _",
            ));
        }
        if rs[..i].iter().any(|x| x.key == r.key) {
            return Err(invalid("readings", "keys must differ"));
        }
        if r.label.trim().is_empty()
            || r.label.chars().count() > 100
            || r.unit.as_ref().is_some_and(|u| u.chars().count() > 20)
        {
            return Err(invalid(
                "readings",
                "each needs a label (up to 100) and a unit up to 20 characters",
            ));
        }
        if let Some(o) = &r.options
            && !valid_options(o)
        {
            return Err(invalid(
                "readings",
                "options take `methods` (a list of names) and `max` (a whole number above 0)",
            ));
        }
        if let (Some(lo), Some(hi)) = (r.normal_low, r.normal_high)
            && lo > hi
        {
            return Err(invalid(
                "readings",
                "the normal range's low end is above its high end",
            ));
        }
    }
    Ok(())
}

/// A reading's options: `methods`, names to pick from, and `max`, a score's
/// highest value. Nothing else.
fn valid_options(o: &serde_json::Value) -> bool {
    let Some(o) = o.as_object() else {
        return o.is_null();
    };
    o.iter().all(|(k, v)| match k.as_str() {
        "methods" => v.as_array().is_some_and(|a| {
            a.len() <= 20
                && a.iter().all(|m| {
                    m.as_str()
                        .is_some_and(|m| !m.trim().is_empty() && m.chars().count() <= 50)
                })
        }),
        "max" => v
            .as_f64()
            .is_some_and(|m| (1.0..=1000.0).contains(&m) && m.fract() == 0.0),
        _ => false,
    })
}

fn name(n: &str) -> Result<String, AppError> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 100 {
        Err(invalid("name", "1 to 100 characters"))
    } else {
        Ok(n.to_owned())
    }
}

/// Add a custom test type.
#[utoipa::path(operation_id = "test_types_create", post, path = "/api/v1/test-types", request_body = CreateTestType, security(("session" = [])),
    responses((status = 201, body = TestType), (status = 409, body = ErrorBody, description = "key_taken"), (status = 422, body = ErrorBody)))]
pub async fn create_type(
    State(state): State<AppState>,
    ApiJson(b): ApiJson<CreateTestType>,
) -> Result<(StatusCode, Json<TestType>), AppError> {
    if !tt::valid_key(&b.key) {
        return Err(invalid("key", "lowercase letters, digits and _"));
    }
    let name = name(&b.name)?;
    check_readings(&b.readings)?;
    let mut tx = state.pool.begin().await?;
    match tt::create(
        &mut tx,
        &b.key,
        &name,
        b.description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty()),
        &b.readings,
    )
    .await?
    {
        tt::Created::New(t) => {
            tx.commit().await?;
            Ok((StatusCode::CREATED, Json(t)))
        }
        tt::Created::KeyTaken => Err(AppError::Conflict {
            code: "key_taken",
            message: "a test type already uses that key",
        }),
    }
}

/// Edit a type, its readings, or archive it. Seeded types can be edited and
/// archived but not deleted (nothing is deleted).
#[utoipa::path(operation_id = "test_types_update", patch, path = "/api/v1/test-types/{id}", params(("id" = Uuid, Path)), request_body = UpdateTestType,
    security(("session" = [])), responses((status = 200, body = TestType), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict or reading_in_use"), (status = 422, body = ErrorBody)))]
pub async fn update_type(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateTestType>,
) -> Result<Json<TestType>, AppError> {
    let n = b.name.as_deref().map(name).transpose()?;
    if let Some(rs) = &b.readings {
        check_readings(rs)?;
    }
    let desc = b
        .description
        .as_ref()
        .map(|d| d.as_deref().map(str::trim).filter(|d| !d.is_empty()));
    let mut tx = state.pool.begin().await?;
    let c = tt::Changes {
        name: n.as_deref(),
        description: desc,
        archived: b.archived,
        readings: b.readings.as_deref(),
    };
    match tt::update(&mut tx, id, b.updated_at, c).await? {
        tt::Edited::Done(t) => {
            tx.commit().await?;
            Ok(Json(t))
        }
        tt::Edited::NotFound => Err(AppError::NotFound),
        tt::Edited::Conflict(current) => {
            Err(record::edited::<TestType>(db::generic::Edit::Conflict(current)).unwrap_err())
        }
        tt::Edited::InUse(msg) => Err(AppError::ConflictWith {
            code: "reading_in_use",
            message: "a reading with results can't be removed or change kind",
            details: serde_json::json!({ "reading": msg }),
        }),
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ResultQuery {
    pub test_type_id: Option<Uuid>,
}

/// A child's results, newest first. With `test_type_id`, every result of that type, without paging.
#[utoipa::path(operation_id = "test_results_list", get, path = "/api/v1/children/{id}/test-results", params(("id" = Uuid, Path), ResultQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<TestResult>), (status = 404, body = ErrorBody)))]
pub async fn list_results(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(f): Query<ResultQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<TestResult>>, AppError> {
    get_child(&state, id).await?;
    if let Some(t) = f.test_type_id {
        use db::generic::Record;
        let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {} FROM test_results WHERE child_id = $1 AND test_type_id = $2 AND deleted_at IS NULL ORDER BY taken_at DESC, id DESC",
            TestResult::COLS
        )))
        .bind(id)
        .bind(t)
        .fetch_all(&state.pool)
        .await?;
        return Ok(Json(Page {
            items,
            next_cursor: None,
        }));
    }
    let limit = q.limit();
    let items =
        db::generic::page::<TestResult>(&state.pool, Some(id), q.from, q.to, q.before()?, limit)
            .await?;
    let next_cursor = next_cursor(&items, limit, |r| (r.taken_at, r.id));
    Ok(Json(Page { items, next_cursor }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateTestResult {
    pub id: Option<Uuid>,
    pub test_type_id: Uuid,
    pub taken_at: Ts,
    /// One of the type's methods when it lists some (bilirubin: TcB or TSB).
    pub method: Option<String>,
    pub appointment_id: Option<Uuid>,
    pub note: Option<String>,
    /// One per reading of the type.
    pub values: Vec<ValueIn>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateTestResult {
    pub updated_at: Ts,
    pub taken_at: Option<Ts>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub method: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    pub appointment_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
    /// Replaces all values.
    pub values: Option<Vec<ValueIn>>,
}

fn method(t: &TestType, m: Option<String>) -> Result<Option<String>, AppError> {
    let m = m.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let allowed = t.methods();
    match &m {
        Some(x) if !allowed.is_empty() && !allowed.contains(x) => {
            Err(invalid("method", "not one of this test's methods"))
        }
        Some(x) if x.chars().count() > 50 => Err(invalid("method", "up to 50 characters")),
        _ => Ok(m),
    }
}

fn values(t: &TestType, v: &[ValueIn]) -> Result<Vec<lab::ValueOut>, AppError> {
    lab::check(&t.rules(), v).map_err(|m| invalid("values", &m))
}

#[utoipa::path(operation_id = "test_results_create", post, path = "/api/v1/children/{id}/test-results", params(("id" = Uuid, Path)), request_body = CreateTestResult,
    security(("session" = [])), responses((status = 201, body = TestResult), (status = 200, body = TestResult, description = "Already logged with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create_result(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<CreateTestResult>,
) -> Result<(StatusCode, Json<TestResult>), AppError> {
    let child = get_child(&state, id).await?;
    let t = db::test_types::get(&state.pool, b.test_type_id)
        .await?
        .ok_or_else(|| invalid("test_type_id", "no such test type"))?;
    if let Some(a) = b.appointment_id {
        check_appointment(&state, child.id, a).await?;
    }
    let taken_at = not_future("taken_at", b.taken_at)?;
    if taken_at.0 < child.born_at.0 - jiff::SignedDuration::from_mins(5) {
        return Err(invalid("taken_at", "can't be before the birth"));
    }
    let n = New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: child.id,
        test_type_id: t.id,
        taken_at,
        method: method(&t, b.method)?,
        appointment_id: b.appointment_id,
        note: clean_note(b.note)?,
        values: values(&t, &b.values)?,
    };
    let mut tx = state.pool.begin().await?;
    let res = db::test_results::create(&mut tx, me.user.id, n).await?;
    record::created(
        tx,
        res,
        |r| r.child_id == child.id && r.test_type_id == t.id,
        || async { Ok(None) },
    )
    .await
}

#[utoipa::path(operation_id = "test_results_get", get, path = "/api/v1/children/{id}/test-results/{result_id}", params(("id" = Uuid, Path), ("result_id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = TestResult), (status = 404, body = ErrorBody)))]
pub async fn get_result(
    State(state): State<AppState>,
    Path((child, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<TestResult>, AppError> {
    let r = record::fetch::<TestResult>(&state, id).await?;
    if r.child_id != child {
        return Err(AppError::NotFound);
    }
    Ok(r)
}

async fn mine(state: &AppState, child: Uuid, id: Uuid) -> Result<TestResult, AppError> {
    db::generic::get::<TestResult>(&state.pool, id)
        .await?
        .filter(|r| r.child_id == child)
        .ok_or(AppError::NotFound)
}

#[utoipa::path(operation_id = "test_results_update", patch, path = "/api/v1/children/{id}/test-results/{result_id}", params(("id" = Uuid, Path), ("result_id" = Uuid, Path)),
    request_body = UpdateTestResult, security(("session" = [])), responses((status = 200, body = TestResult), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update_result(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path((child, id)): Path<(Uuid, Uuid)>,
    ApiJson(b): ApiJson<UpdateTestResult>,
) -> Result<Json<TestResult>, AppError> {
    let r = mine(&state, child, id).await?;
    let t = db::test_types::get(&state.pool, r.test_type_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(Some(a)) = b.appointment_id {
        check_appointment(&state, child, a).await?;
    }
    let c = Changes {
        taken_at: b.taken_at.map(|t| not_future("taken_at", t)).transpose()?,
        method: b.method.map(|m| method(&t, m)).transpose()?,
        appointment_id: b.appointment_id,
        note: clean_note_change(b.note)?,
        values: b.values.as_deref().map(|v| values(&t, v)).transpose()?,
    };
    let mut tx = state.pool.begin().await?;
    let r =
        record::edited(db::test_results::update(&mut tx, me.user.id, id, b.updated_at, c).await?)?;
    tx.commit().await?;
    Ok(Json(r))
}

#[utoipa::path(operation_id = "test_results_delete", delete, path = "/api/v1/children/{id}/test-results/{result_id}", params(("id" = Uuid, Path), ("result_id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete_result(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path((child, id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    mine(&state, child, id).await?;
    record::delete::<TestResult>(&state, &me, id).await
}

#[utoipa::path(operation_id = "test_results_restore", post, path = "/api/v1/children/{id}/test-results/{result_id}/restore", params(("id" = Uuid, Path), ("result_id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = TestResult), (status = 404, body = ErrorBody)))]
pub async fn restore_result(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path((child, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<TestResult>, AppError> {
    mine(&state, child, id).await?;
    record::restore::<TestResult>(&state, &me, id).await
}

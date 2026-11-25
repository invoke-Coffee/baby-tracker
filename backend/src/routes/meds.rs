//! Medicines and doses. Limits give warnings, never blocks.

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
    record::{self, clean_note, clean_note_change, not_future},
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        generic::Created,
        medications::{Dose, DoseChanges, MedEdit, MedFields, Medication, NewDose},
        present,
    },
    domain::meds::{self, Warning},
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Deserialize, utoipa::IntoParams)]
pub struct MedQuery {
    pub child_id: Uuid,
    /// The archived ones instead of the current ones.
    #[serde(default)]
    pub archived: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MedBody {
    pub name: String,
    pub dose: f64,
    pub dose_unit: String,
    pub min_gap_minutes: Option<i32>,
    pub max_per_day: Option<i32>,
    #[serde(default)]
    pub daily: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateMedication {
    pub child_id: Uuid,
    #[serde(flatten)]
    pub med: MedBody,
}

/// Replace the medicine's fields (all of them), and/or archive it.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateMedication {
    pub updated_at: Ts,
    #[serde(flatten)]
    pub med: Option<MedBody>,
    pub archived: Option<bool>,
}

fn fields(b: MedBody) -> Result<MedFields, AppError> {
    let name = b.name.trim().to_owned();
    let unit = b.dose_unit.trim().to_owned();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(invalid("name", "1 to 100 characters"));
    }
    if unit.is_empty() || unit.chars().count() > 20 {
        return Err(invalid("dose_unit", "1 to 20 characters, e.g. ml or drop"));
    }
    if !(b.dose.is_finite() && b.dose > 0.0 && b.dose < 1_000_000.0) {
        return Err(invalid("dose", "a positive number"));
    }
    if b.min_gap_minutes.is_some_and(|m| !(1..=10080).contains(&m)) {
        return Err(invalid("min_gap_minutes", "1 minute to 7 days"));
    }
    if b.max_per_day.is_some_and(|m| !(1..=48).contains(&m)) {
        return Err(invalid("max_per_day", "1 to 48"));
    }
    Ok(MedFields {
        name,
        dose: b.dose,
        dose_unit: unit,
        min_gap_minutes: b.min_gap_minutes,
        max_per_day: b.max_per_day,
        daily: b.daily,
    })
}

#[utoipa::path(operation_id = "medications_list", get, path = "/api/v1/medications", params(MedQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Medication>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(q): Query<MedQuery>,
) -> Result<Json<Vec<Medication>>, AppError> {
    Ok(Json(
        db::medications::list(&state.pool, q.child_id, q.archived).await?,
    ))
}

/// Add a medicine. The app applies the limits given here; it never suggests a dose.
#[utoipa::path(operation_id = "medications_create", post, path = "/api/v1/medications", request_body = CreateMedication,
    security(("session" = [])), responses((status = 201, body = Medication), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateMedication>,
) -> Result<(StatusCode, Json<Medication>), AppError> {
    get_child(&state, b.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let f = fields(b.med)?;
    let mut tx = state.pool.begin().await?;
    let m = db::medications::create(&mut tx, me.user.id, b.child_id, &f).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(m)))
}

#[utoipa::path(operation_id = "medications_update", patch, path = "/api/v1/medications/{id}", params(("id" = Uuid, Path)),
    request_body = UpdateMedication, security(("session" = [])), responses((status = 200, body = Medication),
    (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateMedication>,
) -> Result<Json<Medication>, AppError> {
    let f = b.med.map(fields).transpose()?;
    let mut tx = state.pool.begin().await?;
    match db::medications::update(&mut tx, id, b.updated_at, f.as_ref(), b.archived).await? {
        MedEdit::Done(m) => {
            tx.commit().await?;
            Ok(Json(m))
        }
        MedEdit::NotFound => Err(AppError::NotFound),
        MedEdit::Conflict(current) => {
            Err(record::edited::<Medication>(db::generic::Edit::Conflict(current)).unwrap_err())
        }
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct DoseQuery {
    pub child_id: Uuid,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GiveDose {
    /// Client id, so a queued dose can be resent safely.
    pub id: Option<Uuid>,
    pub medication_id: Uuid,
    /// Defaults to now.
    pub given_at: Option<Ts>,
    /// Defaults to the medicine's usual dose.
    pub dose: Option<f64>,
    pub note: Option<String>,
}

/// A dose, with the warnings that apply to it (it's saved either way).
#[derive(Serialize, utoipa::ToSchema)]
pub struct DoseGiven {
    #[serde(flatten)]
    pub dose: Dose,
    pub warnings: Vec<Warning>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateDose {
    pub updated_at: Ts,
    pub given_at: Option<Ts>,
    pub dose: Option<f64>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

fn check_dose(d: f64) -> Result<f64, AppError> {
    if d.is_finite() && d > 0.0 && d < 1_000_000.0 {
        Ok(d)
    } else {
        Err(invalid("dose", "a positive number"))
    }
}

async fn with_warnings(state: &AppState, med: &Medication, d: Dose) -> Result<DoseGiven, AppError> {
    let others: Vec<jiff::Timestamp> =
        db::medications::recent_times(&state.pool, med.id, Some(d.id))
            .await?
            .into_iter()
            .map(|t| t.0)
            .collect();
    let warnings = if d.deleted_at.is_none() {
        meds::warnings(&med.limits(), d.given_at.0, &others)
    } else {
        vec![]
    };
    Ok(DoseGiven { dose: d, warnings })
}

#[utoipa::path(operation_id = "doses_list", get, path = "/api/v1/medication-doses", params(DoseQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Dose>)))]
pub async fn list_doses(
    State(state): State<AppState>,
    Query(c): Query<DoseQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Dose>>, AppError> {
    let limit = q.limit();
    let items = db::generic::page::<Dose>(
        &state.pool,
        Some(c.child_id),
        q.from,
        q.to,
        q.before()?,
        limit,
    )
    .await?;
    let next_cursor = next_cursor(&items, limit, |d| (d.given_at, d.id));
    Ok(Json(Page { items, next_cursor }))
}

/// Log a dose. Inside the minimum gap or over the daily limit it's still
/// saved, and `warnings` says so.
#[utoipa::path(operation_id = "doses_give", post, path = "/api/v1/medication-doses", request_body = GiveDose, security(("session" = [])), responses(
    (status = 201, body = DoseGiven), (status = 200, body = DoseGiven, description = "Already logged with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn give(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<GiveDose>,
) -> Result<(StatusCode, Json<DoseGiven>), AppError> {
    let med = db::medications::get(&state.pool, b.medication_id)
        .await?
        .ok_or_else(|| invalid("medication_id", "no such medicine"))?;
    let id = b.id.unwrap_or_else(Uuid::new_v4);
    let n = NewDose {
        id,
        medication_id: med.id,
        child_id: med.child_id,
        given_at: not_future("given_at", b.given_at.unwrap_or_else(Ts::now))?,
        dose: check_dose(b.dose.unwrap_or(med.dose))?,
        note: clean_note(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let (status, d) = match db::medications::give(&mut tx, me.user.id, n).await? {
        Created::New(d) => {
            tx.commit().await?;
            (StatusCode::CREATED, d)
        }
        Created::Existing(d) if d.medication_id == med.id => (StatusCode::OK, d),
        Created::Existing(_) => {
            return Err(AppError::Conflict {
                code: "id_conflict",
                message: "that id is already used",
            });
        }
        Created::Running => unreachable!("doses aren't timers"),
    };
    Ok((status, Json(with_warnings(&state, &med, d).await?)))
}

#[utoipa::path(operation_id = "doses_update", patch, path = "/api/v1/medication-doses/{id}", params(("id" = Uuid, Path)), request_body = UpdateDose,
    security(("session" = [])), responses((status = 200, body = DoseGiven), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update_dose(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateDose>,
) -> Result<Json<DoseGiven>, AppError> {
    let c = DoseChanges {
        given_at: b.given_at.map(|t| not_future("given_at", t)).transpose()?,
        dose: b.dose.map(check_dose).transpose()?,
        note: clean_note_change(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let d = record::edited(
        db::medications::update_dose(&mut tx, me.user.id, id, b.updated_at, c).await?,
    )?;
    tx.commit().await?;
    let med = db::medications::get(&state.pool, d.medication_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(with_warnings(&state, &med, d).await?))
}

#[utoipa::path(operation_id = "doses_get", get, path = "/api/v1/medication-doses/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Dose), (status = 404, body = ErrorBody)))]
pub async fn get_dose(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Dose>, AppError> {
    record::fetch::<Dose>(&state, id).await
}

#[utoipa::path(operation_id = "doses_delete", delete, path = "/api/v1/medication-doses/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete_dose(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Dose>(&state, &me, id).await
}

#[utoipa::path(operation_id = "doses_restore", post, path = "/api/v1/medication-doses/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Dose), (status = 404, body = ErrorBody)))]
pub async fn restore_dose(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Dose>, AppError> {
    record::restore::<Dose>(&state, &me, id).await
}

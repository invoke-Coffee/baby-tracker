//! Milestones (when turned on in Settings): the CDC checklists, the child's
//! age (corrected for a baby born early), and marks.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{children::get_child, record::clean_note};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self,
        milestones::{ChildMilestone, Milestone},
        records::{self, Change, Op},
    },
    domain::milestones::{age, checkpoints},
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

/// The child's age and every milestone with its mark.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ChildMilestones {
    /// Birth date in the household's time zone, `YYYY-MM-DD`.
    pub born_on: String,
    /// Today in the household's time zone, `YYYY-MM-DD`.
    pub today: String,
    pub age_days: i64,
    /// Only for a baby born before 37 weeks, until two years old.
    pub corrected_age_days: Option<i64>,
    /// Whole months, from the corrected age when there is one.
    pub age_months: i32,
    /// The checklist due by now (months), if any yet.
    pub current: Option<i32>,
    /// The next checklist (months), if any.
    pub next: Option<i32>,
    pub source: Option<String>,
    pub milestones: Vec<ChildMilestone>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MarkBody {
    /// `YYYY-MM-DD`: not before the birth date, not after today.
    pub achieved_on: String,
    pub note: Option<String>,
}

async fn on(state: &AppState) -> Result<db::settings::Settings, AppError> {
    let s = db::settings::get(&state.pool).await?;
    if s.features.milestones {
        Ok(s)
    } else {
        Err(AppError::FeatureDisabled)
    }
}

/// The reference list.
#[utoipa::path(operation_id = "milestones_list", get, path = "/api/v1/milestones", security(("session" = [])), responses(
    (status = 200, body = Vec<Milestone>),
    (status = 404, body = ErrorBody, description = "feature_disabled"),
))]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<Milestone>>, AppError> {
    on(&state).await?;
    Ok(Json(db::milestones::list(&state.pool).await?))
}

/// The child's milestones, age and checklists.
#[utoipa::path(operation_id = "milestones_for_child", get, path = "/api/v1/children/{id}/milestones", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = ChildMilestones), (status = 404, body = ErrorBody)))]
pub async fn for_child(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ChildMilestones>, AppError> {
    let settings = on(&state).await?;
    let child = get_child(&state, id).await?;
    let tz = settings.tz();
    let born = child.born_at.0.to_zoned_datetime(tz.clone()).date();
    let today = jiff::Timestamp::now().to_zoned_datetime(tz).date();
    let a = age(born, today, child.gestational_age_days);
    let milestones = db::milestones::for_child(&state.pool, id).await?;
    let mut ages: Vec<i32> = milestones.iter().map(|m| m.typical_age_months).collect();
    ages.dedup();
    let (current, next) = checkpoints(a.months(), &ages);
    Ok(Json(ChildMilestones {
        born_on: born.to_string(),
        today: today.to_string(),
        age_days: a.days,
        corrected_age_days: a.corrected_days,
        age_months: a.months(),
        current,
        next,
        source: milestones.iter().find_map(|m| m.source.clone()),
        milestones,
    }))
}

/// Mark a milestone reached (or change its date or note).
#[utoipa::path(operation_id = "milestones_mark", put, path = "/api/v1/children/{id}/milestones/{milestone_id}",
    params(("id" = Uuid, Path), ("milestone_id" = Uuid, Path)), request_body = MarkBody,
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn mark(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path((id, milestone_id)): Path<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<MarkBody>,
) -> Result<StatusCode, AppError> {
    let settings = on(&state).await?;
    let child = get_child(&state, id).await?;
    if !db::milestones::exists(&state.pool, milestone_id).await? {
        return Err(AppError::NotFound);
    }
    let tz = settings.tz();
    let day: Date = body
        .achieved_on
        .trim()
        .parse()
        .map_err(|_| invalid("achieved_on", "a date like 2027-03-14"))?;
    if day < child.born_at.0.to_zoned_datetime(tz.clone()).date() {
        return Err(invalid("achieved_on", "can’t be before the birth date"));
    }
    if day > jiff::Timestamp::now().to_zoned_datetime(tz).date() {
        return Err(invalid("achieved_on", "can’t be in the future"));
    }
    let note = clean_note(body.note)?;
    let mut tx = state.pool.begin().await?;
    let (before, after) = db::milestones::mark(
        &mut tx,
        id,
        milestone_id,
        &day.to_string(),
        note.as_deref(),
        me.user.id,
    )
    .await?;
    let op = if before.is_some() {
        Op::Updated
    } else {
        Op::Created
    };
    records::written(
        &mut tx,
        Change {
            kind: "milestone",
            table: "child_milestones",
            op,
            by: me.user.id,
            child_id: Some(id),
            id: after.id,
            before: before.as_ref(),
            after: Some(&after),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Remove a mark. The history keeps what it was.
#[utoipa::path(operation_id = "milestones_unmark", delete, path = "/api/v1/children/{id}/milestones/{milestone_id}",
    params(("id" = Uuid, Path), ("milestone_id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn unmark(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path((id, milestone_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    on(&state).await?;
    get_child(&state, id).await?;
    let mut tx = state.pool.begin().await?;
    let before = db::milestones::unmark(&mut tx, id, milestone_id)
        .await?
        .ok_or(AppError::NotFound)?;
    records::written(
        &mut tx,
        Change {
            kind: "milestone",
            table: "child_milestones",
            op: Op::Deleted,
            by: me.user.id,
            child_id: Some(id),
            id: before.id,
            before: Some(&before),
            after: None,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

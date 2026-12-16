//! Growth measurements and their WHO percentiles.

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
        children::{Child, Sex},
        measurements::{Changes, Measurement, MeasurementType, New, Source},
        present,
    },
    domain::growth::{self, BAND_Z, MAX_DAY},
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Deserialize, utoipa::IntoParams)]
pub struct MeasurementQuery {
    pub child_id: Uuid,
    #[serde(rename = "type")]
    #[param(rename = "type")]
    pub kind: Option<MeasurementType>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateMeasurement {
    pub id: Option<Uuid>,
    pub child_id: Uuid,
    pub measured_at: Ts,
    #[serde(rename = "type")]
    pub kind: MeasurementType,
    /// Grams for weight, millimetres for length and head.
    pub value: i32,
    /// Required unless `appointment_id` is given (then it's `doctor`).
    pub source: Option<Source>,
    /// The visit it was taken at; sets the source to `doctor`.
    pub appointment_id: Option<Uuid>,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateMeasurement {
    pub updated_at: Ts,
    pub measured_at: Option<Ts>,
    pub value: Option<i32>,
    pub source: Option<Source>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    pub appointment_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

/// A child's measurements, newest first. With `type`, every one of that type
/// (there are few), without paging.
#[utoipa::path(operation_id = "measurements_list", get, path = "/api/v1/measurements", params(MeasurementQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<Measurement>)))]
pub async fn list(
    State(state): State<AppState>,
    Query(c): Query<MeasurementQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Measurement>>, AppError> {
    if let Some(k) = c.kind {
        let mut items = db::measurements::all(&state.pool, c.child_id, Some(k)).await?;
        items.reverse();
        return Ok(Json(Page {
            items,
            next_cursor: None,
        }));
    }
    let limit = q.limit();
    let items = db::generic::page::<Measurement>(
        &state.pool,
        Some(c.child_id),
        q.from,
        q.to,
        q.before()?,
        limit,
    )
    .await?;
    let next_cursor = next_cursor(&items, limit, |m| (m.measured_at, m.id));
    Ok(Json(Page { items, next_cursor }))
}

fn check(kind: MeasurementType, v: i32) -> Result<i32, AppError> {
    if kind.range().contains(&v) {
        Ok(v)
    } else {
        Err(invalid("value", "out of range for this measurement"))
    }
}

#[utoipa::path(operation_id = "measurements_create", post, path = "/api/v1/measurements", request_body = CreateMeasurement, security(("session" = [])), responses(
    (status = 201, body = Measurement), (status = 200, body = Measurement, description = "Already logged with this id"),
    (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<CreateMeasurement>,
) -> Result<(StatusCode, Json<Measurement>), AppError> {
    let child = get_child(&state, b.child_id)
        .await
        .map_err(|_| invalid("child_id", "no such child"))?;
    let measured_at = not_future("measured_at", b.measured_at)?;
    // A few minutes' slack: the birth measurements are often logged at the birth time.
    if measured_at.0 < child.born_at.0 - jiff::SignedDuration::from_mins(5) {
        return Err(invalid("measured_at", "can't be before the birth"));
    }
    if let Some(a) = b.appointment_id {
        super::appointments::check_appointment(&state, child.id, a).await?;
    }
    let source = match (b.appointment_id, b.source) {
        (Some(_), _) => Source::Doctor,
        (None, Some(s)) => s,
        (None, None) => return Err(invalid("source", "doctor or home")),
    };
    let n = New {
        id: b.id.unwrap_or_else(Uuid::new_v4),
        child_id: b.child_id,
        measured_at,
        kind: b.kind,
        value: check(b.kind, b.value)?,
        source,
        appointment_id: b.appointment_id,
        note: clean_note(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let res = db::measurements::create(&mut tx, me.user.id, n).await?;
    record::created(tx, res, |m| m.child_id == child.id, || async { Ok(None) }).await
}

#[utoipa::path(operation_id = "measurements_get", get, path = "/api/v1/measurements/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Measurement), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Measurement>, AppError> {
    record::fetch::<Measurement>(&state, id).await
}

#[utoipa::path(operation_id = "measurements_update", patch, path = "/api/v1/measurements/{id}", params(("id" = Uuid, Path)), request_body = UpdateMeasurement,
    security(("session" = [])), responses((status = 200, body = Measurement), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateMeasurement>,
) -> Result<Json<Measurement>, AppError> {
    if let Some(Some(a)) = b.appointment_id {
        let m = db::generic::get::<Measurement>(&state.pool, id)
            .await?
            .ok_or(AppError::NotFound)?;
        super::appointments::check_appointment(&state, m.child_id, a).await?;
    }
    let c = Changes {
        measured_at: b
            .measured_at
            .map(|t| not_future("measured_at", t))
            .transpose()?,
        value: b.value,
        source: b.source,
        appointment_id: b.appointment_id,
        note: clean_note_change(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let m =
        record::edited(db::measurements::update(&mut tx, me.user.id, id, b.updated_at, c).await?)?;
    tx.commit().await?;
    Ok(Json(m))
}

#[utoipa::path(operation_id = "measurements_delete", delete, path = "/api/v1/measurements/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Measurement>(&state, &me, id).await
}

#[utoipa::path(operation_id = "measurements_restore", post, path = "/api/v1/measurements/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Measurement), (status = 404, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Measurement>, AppError> {
    record::restore::<Measurement>(&state, &me, id).await
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct PercentileQuery {
    pub child_id: Uuid,
}

/// One measurement with where it sits on the WHO curves.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Point {
    pub id: Uuid,
    pub measured_at: Ts,
    pub source: Source,
    /// Grams or millimetres.
    pub value: i32,
    /// Days since birth, on the household's calendar.
    pub age_days: i64,
    /// The age the percentile is read at: corrected for a baby born early.
    /// Negative before term-equivalent age.
    pub reading_age_days: i64,
    /// `null` outside the WHO tables (before term-equivalent age, or after five years).
    pub z: Option<f64>,
    pub percentile: Option<f64>,
}

/// The WHO curves at one age, in grams or millimetres.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Band {
    pub age_days: i64,
    pub p3: f64,
    pub p15: f64,
    pub p50: f64,
    pub p85: f64,
    pub p97: f64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Series {
    #[serde(rename = "type")]
    pub kind: MeasurementType,
    pub points: Vec<Point>,
    pub bands: Vec<Band>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Percentiles {
    pub sex: Sex,
    /// Ages are corrected (born before 37 weeks and younger than 24 months now).
    pub corrected: bool,
    /// How many days early the baby was born; ages are moved back by this.
    pub correction_days: i64,
    pub series: Vec<Series>,
}

fn age_days(child: &Child, at: Ts, tz: &jiff::tz::TimeZone) -> i64 {
    let d = |t: Ts| t.0.to_zoned_datetime(tz.clone()).date();
    d(at).duration_since(d(child.born_at)).as_hours() / 24
}

/// Percentile bands from `0` to `to`, about 150 points.
fn bands(kind: MeasurementType, sex: Sex, to: i64) -> Vec<Band> {
    let step = (to / 150).max(1);
    let mut out = vec![];
    let mut a = 0;
    loop {
        let p = growth::lms(kind.indicator(), sex, a).expect("in range");
        let v = |z: f64| (kind.from_who(growth::value_at(p, z)) * 10.0).round() / 10.0;
        out.push(Band {
            age_days: a,
            p3: v(BAND_Z[0].1),
            p15: v(BAND_Z[1].1),
            p50: v(BAND_Z[2].1),
            p85: v(BAND_Z[3].1),
            p97: v(BAND_Z[4].1),
        });
        if a >= to {
            return out;
        }
        a = (a + step).min(to);
    }
}

/// Each measurement with its WHO percentile (by corrected age when it
/// applies), and the 3rd, 15th, 50th, 85th and 97th percentile curves.
#[utoipa::path(operation_id = "measurements_percentiles", get, path = "/api/v1/measurements/percentiles", params(PercentileQuery), security(("session" = [])),
    responses((status = 200, body = Percentiles), (status = 404, body = ErrorBody)))]
pub async fn percentiles(
    State(state): State<AppState>,
    Query(q): Query<PercentileQuery>,
) -> Result<Json<Percentiles>, AppError> {
    let child = get_child(&state, q.child_id).await?;
    let tz = db::settings::get(&state.pool).await?.tz();
    let all = db::measurements::all(&state.pool, child.id, None).await?;
    let today = age_days(&child, Ts::now(), &tz);
    let (today_reading, corrected_now) = growth::reading_age(today, child.gestational_age_days);
    let series = MeasurementType::ALL
        .into_iter()
        .map(|kind| {
            let points: Vec<Point> = all
                .iter()
                .filter(|m| m.kind == kind)
                .map(|m| {
                    let age = age_days(&child, m.measured_at, &tz);
                    let (reading, _) = growth::reading_age(age, child.gestational_age_days);
                    let z = growth::lms(kind.indicator(), child.sex, reading).map(|p| {
                        growth::z_score(kind.indicator(), p, kind.to_who(f64::from(m.value)))
                    });
                    Point {
                        id: m.id,
                        measured_at: m.measured_at,
                        source: m.source,
                        value: m.value,
                        age_days: age,
                        reading_age_days: reading,
                        z: z.map(|z| (z * 100.0).round() / 100.0),
                        percentile: z.map(|z| (growth::phi(z) * 1000.0).round() / 10.0),
                    }
                })
                .collect();
            // The curves run past the newest point and today, by two months, at least six months.
            let newest = points.iter().map(|p| p.reading_age_days).max().unwrap_or(0);
            let to = (newest.max(today_reading) + 61).clamp(183, MAX_DAY);
            Series {
                kind,
                bands: bands(kind, child.sex, to),
                points,
            }
        })
        .collect::<Vec<Series>>();
    // Past 24 months, earlier points are still plotted at corrected age, so
    // the charts stay labelled corrected while they show any.
    let corrected = corrected_now
        || series
            .iter()
            .flat_map(|s| &s.points)
            .any(|p| p.reading_age_days != p.age_days);
    let correction_days = if corrected {
        -growth::reading_age(0, child.gestational_age_days).0
    } else {
        0
    };
    Ok(Json(Percentiles {
        sex: child.sex,
        corrected,
        correction_days,
        series,
    }))
}

//! Growth measurements: weight in grams, length and head in millimetres.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, unchanged},
    records::Op,
};
use crate::domain::growth::Indicator;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "measurement_type", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MeasurementType {
    WeightG,
    LengthMm,
    HeadMm,
}

impl MeasurementType {
    pub const ALL: [MeasurementType; 3] = [Self::WeightG, Self::LengthMm, Self::HeadMm];
    /// Accepted values, in the type's unit.
    pub fn range(self) -> std::ops::RangeInclusive<i32> {
        match self {
            Self::WeightG => 300..=40_000,
            Self::LengthMm => 200..=1300,
            Self::HeadMm => 200..=600,
        }
    }
    pub fn indicator(self) -> Indicator {
        match self {
            Self::WeightG => Indicator::Weight,
            Self::LengthMm => Indicator::Length,
            Self::HeadMm => Indicator::Head,
        }
    }
    /// From the stored unit (g, mm) to the WHO tables' unit (kg, cm).
    pub fn to_who(self, v: f64) -> f64 {
        match self {
            Self::WeightG => v / 1000.0,
            _ => v / 10.0,
        }
    }
    pub fn from_who(self, v: f64) -> f64 {
        match self {
            Self::WeightG => v * 1000.0,
            _ => v * 10.0,
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "measurement_source", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Doctor,
    Home,
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Measurement {
    pub id: Uuid,
    pub child_id: Uuid,
    pub measured_at: Ts,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub kind: MeasurementType,
    /// Grams for weight, millimetres for length and head.
    pub value: i32,
    pub source: Source,
    /// The visit it was taken at, if any.
    pub appointment_id: Option<Uuid>,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Measurement {
    const TABLE: &'static str = "measurements";
    const KIND: &'static str = "measurement";
    const COLS: &'static str = "id, child_id, measured_at, type, value, source, appointment_id, note, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "measured_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
    }
    fn at(&self) -> Ts {
        self.measured_at
    }
    fn deleted_at(&self) -> Option<Ts> {
        self.deleted_at
    }
    fn updated_at(&self) -> Ts {
        self.updated_at
    }
}

pub struct New {
    pub id: Uuid,
    pub child_id: Uuid,
    pub measured_at: Ts,
    pub kind: MeasurementType,
    pub value: i32,
    pub source: Source,
    pub appointment_id: Option<Uuid>,
    pub note: Option<String>,
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created<Measurement>> {
    let m: Option<Measurement> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO measurements (id, child_id, measured_at, type, value, source, note, created_by, appointment_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT (id) DO NOTHING RETURNING {}",
        Measurement::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.measured_at)
    .bind(n.kind)
    .bind(n.value)
    .bind(n.source)
    .bind(&n.note)
    .bind(by)
    .bind(n.appointment_id)
    .fetch_optional(&mut *tx)
    .await?;
    match m {
        Some(m) => {
            generic::log(tx, Op::Created, by, None, &m).await?;
            Ok(Created::New(m))
        }
        None => Ok(Created::Existing(
            generic::get(&mut *tx, n.id)
                .await?
                .expect("conflicting row exists"),
        )),
    }
}

/// A child's live measurements, oldest first, optionally of one type.
pub async fn all(
    db: impl PgExecutor<'_>,
    child: Uuid,
    kind: Option<MeasurementType>,
) -> sqlx::Result<Vec<Measurement>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM measurements WHERE child_id = $1 AND deleted_at IS NULL AND ($2::measurement_type IS NULL OR type = $2)
         ORDER BY measured_at, id",
        Measurement::COLS
    )))
    .bind(child)
    .bind(kind)
    .fetch_all(db)
    .await
}

#[derive(Default)]
pub struct Changes {
    pub measured_at: Option<Ts>,
    pub value: Option<i32>,
    pub source: Option<Source>,
    pub appointment_id: Option<Option<Uuid>>,
    pub note: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Measurement>> {
    let Some(before) = generic::lock_live::<Measurement>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut m = before.clone();
    if let Some(v) = c.measured_at {
        m.measured_at = v;
    }
    if let Some(v) = c.value {
        if !m.kind.range().contains(&v) {
            return Ok(Edit::Invalid("value", "out of range for this measurement"));
        }
        m.value = v;
    }
    if let Some(v) = c.source {
        m.source = v;
    }
    if let Some(v) = c.appointment_id {
        m.appointment_id = v;
    }
    if let Some(v) = c.note {
        m.note = v;
    }
    if unchanged(&before, &m) {
        return Ok(Edit::Done(before));
    }
    let after: Measurement = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE measurements SET measured_at = $2, value = $3, source = $4, note = $5, appointment_id = $6, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Measurement::COLS
    )))
    .bind(id)
    .bind(m.measured_at)
    .bind(m.value)
    .bind(m.source)
    .bind(&m.note)
    .bind(m.appointment_id)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

/// The live measurements taken at a visit.
pub async fn for_appointment(
    db: impl PgExecutor<'_>,
    appointment: Uuid,
) -> sqlx::Result<Vec<Measurement>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM measurements WHERE appointment_id = $1 AND deleted_at IS NULL ORDER BY type",
        Measurement::COLS
    )))
    .bind(appointment)
    .fetch_all(db)
    .await
}

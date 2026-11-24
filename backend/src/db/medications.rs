//! A child's medicines (configuration, archived rather than deleted) and the
//! doses given (care records).

use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, unchanged},
    records::{self, Op},
};
use crate::domain::meds::Limits;

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Medication {
    pub id: Uuid,
    pub child_id: Uuid,
    pub name: String,
    /// The usual dose, in `dose_unit`.
    pub dose: f64,
    pub dose_unit: String,
    pub min_gap_minutes: Option<i32>,
    pub max_per_day: Option<i32>,
    /// Shows done or not done for today.
    pub daily: bool,
    pub archived_at: Option<Ts>,
    pub created_at: Ts,
    pub updated_at: Ts,
}

impl Medication {
    pub fn limits(&self) -> Limits {
        Limits {
            min_gap_minutes: self.min_gap_minutes,
            max_per_day: self.max_per_day,
        }
    }
}

const MED_COLS: &str = "id, child_id, name, dose::float8 AS dose, dose_unit, min_gap_minutes, max_per_day, daily, archived_at, created_at, updated_at";

pub async fn list(
    db: impl PgExecutor<'_>,
    child: Uuid,
    archived: bool,
) -> sqlx::Result<Vec<Medication>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {MED_COLS} FROM medications WHERE child_id = $1 AND (archived_at IS NOT NULL) = $2 ORDER BY daily DESC, name, id"
    )))
    .bind(child)
    .bind(archived)
    .fetch_all(db)
    .await
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Medication>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {MED_COLS} FROM medications WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(db)
    .await
}

pub struct MedFields {
    pub name: String,
    pub dose: f64,
    pub dose_unit: String,
    pub min_gap_minutes: Option<i32>,
    pub max_per_day: Option<i32>,
    pub daily: bool,
}

pub async fn create(
    tx: &mut PgConnection,
    by: Uuid,
    child: Uuid,
    f: &MedFields,
) -> sqlx::Result<Medication> {
    let m: Medication = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO medications (child_id, name, dose, dose_unit, min_gap_minutes, max_per_day, daily, created_by)
         VALUES ($1, $2, round($3::numeric, 3), $4, $5, $6, $7, $8) RETURNING {MED_COLS}"
    )))
    .bind(child)
    .bind(&f.name)
    .bind(f.dose)
    .bind(&f.dose_unit)
    .bind(f.min_gap_minutes)
    .bind(f.max_per_day)
    .bind(f.daily)
    .bind(by)
    .fetch_one(&mut *tx)
    .await?;
    records::notify(tx, "medication", Op::Created, Some(child), m.id).await?;
    Ok(m)
}

pub enum MedEdit {
    Done(Medication),
    NotFound,
    Conflict(Medication),
}

/// Replace the fields, or archive / unarchive.
pub async fn update(
    tx: &mut PgConnection,
    id: Uuid,
    seen: Ts,
    f: Option<&MedFields>,
    archived: Option<bool>,
) -> sqlx::Result<MedEdit> {
    let Some(before): Option<Medication> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {MED_COLS} FROM medications WHERE id = $1 FOR UPDATE"
    )))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(MedEdit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(MedEdit::Conflict(before));
    }
    let after: Medication = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE medications SET
           name = CASE WHEN $2 THEN $3 ELSE name END,
           dose = CASE WHEN $2 THEN round($4::numeric, 3) ELSE dose END,
           dose_unit = CASE WHEN $2 THEN $5 ELSE dose_unit END,
           min_gap_minutes = CASE WHEN $2 THEN $6 ELSE min_gap_minutes END,
           max_per_day = CASE WHEN $2 THEN $7 ELSE max_per_day END,
           daily = CASE WHEN $2 THEN $8 ELSE daily END,
           archived_at = CASE WHEN $9::bool IS NULL THEN archived_at WHEN $9 THEN coalesce(archived_at, now()) ELSE NULL END,
           updated_at = now()
         WHERE id = $1 RETURNING {MED_COLS}"
    )))
    .bind(id)
    .bind(f.is_some())
    .bind(f.map(|f| f.name.clone()))
    .bind(f.map(|f| f.dose))
    .bind(f.map(|f| f.dose_unit.clone()))
    .bind(f.and_then(|f| f.min_gap_minutes))
    .bind(f.and_then(|f| f.max_per_day))
    .bind(f.map(|f| f.daily))
    .bind(archived)
    .fetch_one(&mut *tx)
    .await?;
    records::notify(tx, "medication", Op::Updated, Some(after.child_id), id).await?;
    Ok(MedEdit::Done(after))
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Dose {
    pub id: Uuid,
    pub child_id: Uuid,
    pub medication_id: Uuid,
    pub given_at: Ts,
    pub dose: f64,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Dose {
    const TABLE: &'static str = "medication_doses";
    const KIND: &'static str = "dose";
    const COLS: &'static str = "id, child_id, medication_id, given_at, dose::float8 AS dose, note, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "given_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
    }
    fn at(&self) -> Ts {
        self.given_at
    }
    fn deleted_at(&self) -> Option<Ts> {
        self.deleted_at
    }
    fn updated_at(&self) -> Ts {
        self.updated_at
    }
}

pub struct NewDose {
    pub id: Uuid,
    pub medication_id: Uuid,
    pub child_id: Uuid,
    pub given_at: Ts,
    pub dose: f64,
    pub note: Option<String>,
}

pub async fn give(tx: &mut PgConnection, by: Uuid, n: NewDose) -> sqlx::Result<Created<Dose>> {
    let d: Option<Dose> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO medication_doses (id, child_id, medication_id, given_at, dose, note, created_by)
         VALUES ($1, $2, $3, $4, round($5::numeric, 3), $6, $7)
         ON CONFLICT (id) DO NOTHING RETURNING {}",
        Dose::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.medication_id)
    .bind(n.given_at)
    .bind(n.dose)
    .bind(&n.note)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    match d {
        Some(d) => {
            generic::log(tx, Op::Created, by, None, &d).await?;
            Ok(Created::New(d))
        }
        None => Ok(Created::Existing(
            generic::get(&mut *tx, n.id)
                .await?
                .expect("conflicting row exists"),
        )),
    }
}

/// A medicine's live doses, newest first (enough for any 24-hour limit).
pub async fn recent_times(
    db: impl PgExecutor<'_>,
    med: Uuid,
    except: Option<Uuid>,
) -> sqlx::Result<Vec<Ts>> {
    sqlx::query_scalar(
        "SELECT given_at FROM medication_doses
         WHERE medication_id = $1 AND deleted_at IS NULL AND id IS DISTINCT FROM $2
         ORDER BY given_at DESC LIMIT 200",
    )
    .bind(med)
    .bind(except)
    .fetch_all(db)
    .await
}

#[derive(Default)]
pub struct DoseChanges {
    pub given_at: Option<Ts>,
    pub dose: Option<f64>,
    pub note: Option<Option<String>>,
}

pub async fn update_dose(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: DoseChanges,
) -> sqlx::Result<Edit<Dose>> {
    let Some(before) = generic::lock_live::<Dose>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut d = before.clone();
    if let Some(v) = c.given_at {
        d.given_at = v;
    }
    if let Some(v) = c.dose {
        d.dose = v;
    }
    if let Some(v) = c.note {
        d.note = v;
    }
    if unchanged(&before, &d) {
        return Ok(Edit::Done(before));
    }
    let after: Dose = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE medication_doses SET given_at = $2, dose = round($3::numeric, 3), note = $4, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Dose::COLS
    )))
    .bind(id)
    .bind(d.given_at)
    .bind(d.dose)
    .bind(&d.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

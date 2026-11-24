//! Appointments: a log of visits, each a hub for its measurements, results
//! and documents.

use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, unchanged},
    records::Op,
};

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Appointment {
    pub id: Uuid,
    pub child_id: Uuid,
    pub visited_at: Ts,
    pub provider: Option<String>,
    pub reason: Option<String>,
    pub notes: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Appointment {
    const TABLE: &'static str = "appointments";
    const KIND: &'static str = "appointment";
    const COLS: &'static str = "id, child_id, visited_at, provider, reason, notes, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "visited_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
    }
    fn at(&self) -> Ts {
        self.visited_at
    }
    fn deleted_at(&self) -> Option<Ts> {
        self.deleted_at
    }
    fn updated_at(&self) -> Ts {
        self.updated_at
    }
}

pub struct Fields {
    pub visited_at: Ts,
    pub provider: Option<String>,
    pub reason: Option<String>,
    pub notes: Option<String>,
}

pub async fn create(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    child: Uuid,
    f: Fields,
) -> sqlx::Result<Created<Appointment>> {
    let a: Option<Appointment> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO appointments (id, child_id, visited_at, provider, reason, notes, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO NOTHING RETURNING {}",
        Appointment::COLS
    )))
    .bind(id)
    .bind(child)
    .bind(f.visited_at)
    .bind(&f.provider)
    .bind(&f.reason)
    .bind(&f.notes)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    match a {
        Some(a) => {
            generic::log(tx, Op::Created, by, None, &a).await?;
            Ok(Created::New(a))
        }
        None => Ok(Created::Existing(
            generic::get(&mut *tx, id)
                .await?
                .expect("conflicting row exists"),
        )),
    }
}

#[derive(Default)]
pub struct Changes {
    pub visited_at: Option<Ts>,
    pub provider: Option<Option<String>>,
    pub reason: Option<Option<String>>,
    pub notes: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Appointment>> {
    let Some(before) = generic::lock_live::<Appointment>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut a = before.clone();
    if let Some(v) = c.visited_at {
        a.visited_at = v;
    }
    if let Some(v) = c.provider {
        a.provider = v;
    }
    if let Some(v) = c.reason {
        a.reason = v;
    }
    if let Some(v) = c.notes {
        a.notes = v;
    }
    if unchanged(&before, &a) {
        return Ok(Edit::Done(before));
    }
    let after: Appointment = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE appointments SET visited_at = $2, provider = $3, reason = $4, notes = $5, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Appointment::COLS
    )))
    .bind(id)
    .bind(a.visited_at)
    .bind(&a.provider)
    .bind(&a.reason)
    .bind(&a.notes)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

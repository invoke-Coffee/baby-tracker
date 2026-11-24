//! Temperatures, in hundredths of a degree Celsius.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, unchanged},
    records::Op,
};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "temp_method", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Rectal,
    Armpit,
    Ear,
    Forehead,
}

/// Accepted readings: 30.00 to 45.00 °C.
pub const RANGE_CC: std::ops::RangeInclusive<i32> = 3000..=4500;

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Temperature {
    pub id: Uuid,
    pub child_id: Uuid,
    pub taken_at: Ts,
    /// Hundredths of a degree Celsius: 3750 is 37.5 °C.
    pub temp_cc: i32,
    pub method: Method,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Temperature {
    const TABLE: &'static str = "temperatures";
    const KIND: &'static str = "temperature";
    const COLS: &'static str = "id, child_id, taken_at, temp_cc, method, note, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "taken_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
    }
    fn at(&self) -> Ts {
        self.taken_at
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
    pub taken_at: Ts,
    pub temp_cc: i32,
    pub method: Method,
    pub note: Option<String>,
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created<Temperature>> {
    let t: Option<Temperature> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO temperatures (id, child_id, taken_at, temp_cc, method, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO NOTHING RETURNING {}",
        Temperature::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.taken_at)
    .bind(n.temp_cc)
    .bind(n.method)
    .bind(&n.note)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    match t {
        Some(t) => {
            generic::log(tx, Op::Created, by, None, &t).await?;
            Ok(Created::New(t))
        }
        None => Ok(Created::Existing(
            generic::get(&mut *tx, n.id)
                .await?
                .expect("conflicting row exists"),
        )),
    }
}

/// The newest live reading.
pub async fn latest(
    db: impl sqlx::PgExecutor<'_>,
    child: Uuid,
) -> sqlx::Result<Option<Temperature>> {
    Ok(
        generic::page::<Temperature>(db, Some(child), None, None, None, 1)
            .await?
            .into_iter()
            .next(),
    )
}

#[derive(Default)]
pub struct Changes {
    pub taken_at: Option<Ts>,
    pub temp_cc: Option<i32>,
    pub method: Option<Method>,
    pub note: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Temperature>> {
    let Some(before) = generic::lock_live::<Temperature>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut t = before.clone();
    if let Some(v) = c.taken_at {
        t.taken_at = v;
    }
    if let Some(v) = c.temp_cc {
        t.temp_cc = v;
    }
    if let Some(v) = c.method {
        t.method = v;
    }
    if let Some(v) = c.note {
        t.note = v;
    }
    if unchanged(&before, &t) {
        return Ok(Edit::Done(before));
    }
    let after: Temperature = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE temperatures SET taken_at = $2, temp_cc = $3, method = $4, note = $5, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Temperature::COLS
    )))
    .bind(id)
    .bind(t.taken_at)
    .bind(t.temp_cc)
    .bind(t.method)
    .bind(&t.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

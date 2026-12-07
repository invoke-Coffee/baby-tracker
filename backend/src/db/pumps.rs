//! Pumping: a household record (no child), one running timer per person.

use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, Stopped, is_running_violation, unchanged},
    records::{self, Op},
};

/// Amounts are either `left_ml` and `right_ml` or a single `total_ml`.
#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Pump {
    pub id: Uuid,
    pub pumped_by: Uuid,
    pub started_at: Ts,
    pub ended_at: Option<Ts>,
    pub left_ml: Option<i32>,
    pub right_ml: Option<i32>,
    pub total_ml: Option<i32>,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Pump {
    const TABLE: &'static str = "pumps";
    const KIND: &'static str = "pump";
    const COLS: &'static str = "id, pumped_by, started_at, ended_at, left_ml, right_ml, total_ml, note, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "started_at";
    const CHILD: Option<&'static str> = None;
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        None
    }
    fn at(&self) -> Ts {
        self.started_at
    }
    fn deleted_at(&self) -> Option<Ts> {
        self.deleted_at
    }
    fn updated_at(&self) -> Ts {
        self.updated_at
    }
}

/// Either the two sides or a total; all optional.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Amounts {
    pub left_ml: Option<i32>,
    pub right_ml: Option<i32>,
    pub total_ml: Option<i32>,
}

impl Amounts {
    pub fn check(&self) -> Result<(), (&'static str, &'static str)> {
        if self.total_ml.is_some() && (self.left_ml.is_some() || self.right_ml.is_some()) {
            return Err(("total_ml", "give either the two sides or a total, not both"));
        }
        for (f, v, max) in [
            ("left_ml", self.left_ml, 1000),
            ("right_ml", self.right_ml, 1000),
            ("total_ml", self.total_ml, 2000),
        ] {
            if v.is_some_and(|v| v < 0 || v > max) {
                return Err((f, "out of range"));
            }
        }
        Ok(())
    }
}

pub struct New {
    pub id: Uuid,
    pub started_at: Ts,
    pub ended_at: Option<Ts>,
    pub amounts: Amounts,
    pub note: Option<String>,
}

/// Running pumps, everyone's, oldest first.
pub async fn running(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<Pump>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM pumps WHERE ended_at IS NULL AND deleted_at IS NULL ORDER BY started_at",
        Pump::COLS
    )))
    .fetch_all(db)
    .await
}

/// The household's most recent pump, running or not.
pub async fn latest(db: impl PgExecutor<'_>) -> sqlx::Result<Option<Pump>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM pumps WHERE deleted_at IS NULL ORDER BY started_at DESC, id DESC LIMIT 1",
        Pump::COLS
    )))
    .fetch_optional(db)
    .await
}

pub async fn running_for(db: impl PgExecutor<'_>, user: Uuid) -> sqlx::Result<Option<Pump>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM pumps WHERE pumped_by = $1 AND ended_at IS NULL AND deleted_at IS NULL",
        Pump::COLS
    )))
    .bind(user)
    .fetch_optional(db)
    .await
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created<Pump>> {
    let res = sqlx::query_as::<_, Pump>(sqlx::AssertSqlSafe(format!(
        "INSERT INTO pumps (id, pumped_by, started_at, ended_at, left_ml, right_ml, total_ml, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $2)
         ON CONFLICT (id) DO NOTHING RETURNING {}",
        Pump::COLS
    )))
    .bind(n.id)
    .bind(by)
    .bind(n.started_at)
    .bind(n.ended_at)
    .bind(n.amounts.left_ml)
    .bind(n.amounts.right_ml)
    .bind(n.amounts.total_ml)
    .bind(&n.note)
    .fetch_optional(&mut *tx)
    .await;
    match res {
        Ok(Some(p)) => {
            generic::log(tx, Op::Created, by, None, &p).await?;
            Ok(Created::New(p))
        }
        Ok(None) => Ok(Created::Existing(
            generic::get(&mut *tx, n.id)
                .await?
                .expect("conflicting row exists"),
        )),
        Err(e) if is_running_violation(&e) => Ok(Created::Running),
        Err(e) => Err(e),
    }
}

/// Stop, with the amounts if known. A repeated stop returns the pump unchanged.
pub async fn stop(
    tx: &mut PgConnection,
    id: Uuid,
    ended_at: Ts,
    a: Amounts,
) -> sqlx::Result<Stopped<Pump>> {
    let Some(before) = generic::lock_live::<Pump>(tx, id).await? else {
        return Ok(Stopped::NotFound);
    };
    if before.ended_at.is_some() {
        return Ok(Stopped::Done(before));
    }
    if ended_at < before.started_at {
        return Ok(Stopped::TooEarly);
    }
    let after: Pump = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE pumps SET ended_at = $2, left_ml = $3, right_ml = $4, total_ml = $5, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Pump::COLS
    )))
    .bind(id)
    .bind(ended_at)
    .bind(a.left_ml)
    .bind(a.right_ml)
    .bind(a.total_ml)
    .fetch_one(&mut *tx)
    .await?;
    records::notify(tx, Pump::KIND, Op::Updated, None, id).await?;
    Ok(Stopped::Done(after))
}

#[derive(Default)]
pub struct Changes {
    pub started_at: Option<Ts>,
    pub ended_at: Option<Ts>,
    /// Replaces all three amounts when present.
    pub amounts: Option<Amounts>,
    pub note: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Pump>> {
    let Some(before) = generic::lock_live::<Pump>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut p = before.clone();
    if let Some(v) = c.started_at {
        p.started_at = v;
    }
    if let Some(v) = c.ended_at {
        if before.ended_at.is_none() {
            return Ok(Edit::Invalid(
                "ended_at",
                "stop the timer to end a running pump",
            ));
        }
        p.ended_at = Some(v);
    }
    if let Some(a) = c.amounts {
        p.left_ml = a.left_ml;
        p.right_ml = a.right_ml;
        p.total_ml = a.total_ml;
    }
    if let Some(v) = c.note {
        p.note = v;
    }
    if p.ended_at.is_some_and(|e| e < p.started_at) {
        return Ok(Edit::Invalid("ended_at", "can't be before the start"));
    }
    if unchanged(&before, &p) {
        return Ok(Edit::Done(before));
    }
    let after: Pump = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE pumps SET started_at = $2, ended_at = $3, left_ml = $4, right_ml = $5,
           total_ml = $6, note = $7, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Pump::COLS
    )))
    .bind(id)
    .bind(p.started_at)
    .bind(p.ended_at)
    .bind(p.left_ml)
    .bind(p.right_ml)
    .bind(p.total_ml)
    .bind(&p.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

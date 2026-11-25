//! The milk stash: derived from pumps, breast-milk bottles and adjustments.

use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Record},
    records::Op,
};

/// A manual change: milk thrown out, or a correction to what's really there.
#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Adjustment {
    pub id: Uuid,
    pub at: Ts,
    pub delta_ml: i32,
    pub reason: String,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Adjustment {
    const TABLE: &'static str = "milk_stash_adjustments";
    const KIND: &'static str = "stash_adjustment";
    const COLS: &'static str =
        "id, at, delta_ml, reason, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "at";
    const CHILD: Option<&'static str> = None;
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        None
    }
    fn at(&self) -> Ts {
        self.at
    }
    fn deleted_at(&self) -> Option<Ts> {
        self.deleted_at
    }
    fn updated_at(&self) -> Ts {
        self.updated_at
    }
}

pub async fn adjust(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    at: Ts,
    delta_ml: i32,
    reason: &str,
) -> sqlx::Result<Created<Adjustment>> {
    let a: Option<Adjustment> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO milk_stash_adjustments (id, at, delta_ml, reason, created_by) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (id) DO NOTHING RETURNING {}",
        Adjustment::COLS
    )))
    .bind(id)
    .bind(at)
    .bind(delta_ml)
    .bind(reason)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum StashSource {
    Pump,
    Bottle,
    Adjustment,
}

/// One change to the stash.
#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Change {
    pub source: StashSource,
    /// The pump, bottle feed or adjustment.
    pub id: Uuid,
    pub at: Ts,
    pub delta_ml: i32,
    /// The bottle's child.
    pub child_id: Option<Uuid>,
    /// An adjustment's reason.
    pub reason: Option<String>,
}

/// Every live change. A pump counts once it has an amount; a bottle counts the
/// amount prepared (not what was drunk), and only for breast milk.
const CHANGES: &str = "
  SELECT 'pump'::text AS source, id, coalesce(ended_at, started_at) AS at,
         coalesce(total_ml, coalesce(left_ml, 0) + coalesce(right_ml, 0)) AS delta_ml, NULL::uuid AS child_id, NULL::text AS reason
    FROM pumps WHERE deleted_at IS NULL AND ended_at IS NOT NULL
     AND (total_ml IS NOT NULL OR left_ml IS NOT NULL OR right_ml IS NOT NULL)
  UNION ALL
  SELECT 'bottle', id, started_at, -amount_ml, child_id, NULL
    FROM feeds WHERE kind = 'bottle' AND milk_type = 'breast_milk' AND deleted_at IS NULL AND amount_ml IS NOT NULL
  UNION ALL
  SELECT 'adjustment', id, at, delta_ml, NULL, reason
    FROM milk_stash_adjustments WHERE deleted_at IS NULL";

pub async fn total(db: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT coalesce(sum(delta_ml), 0)::int8 FROM ({CHANGES}) c"
    )))
    .fetch_one(db)
    .await
}

/// The newest changes, newest first.
pub async fn recent(db: impl PgExecutor<'_>, limit: i64) -> sqlx::Result<Vec<Change>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM ({CHANGES}) c WHERE delta_ml <> 0 ORDER BY at DESC, id DESC LIMIT $1"
    )))
    .bind(limit)
    .fetch_all(db)
    .await
}

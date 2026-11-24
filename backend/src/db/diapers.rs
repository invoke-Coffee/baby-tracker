//! Diapers: the reference implementation of a care record. Later record types
//! copy this shape: idempotent create by client id, PATCH guarded by
//! `updated_at`, soft delete and restore, history and events in one transaction.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use super::{
    Ts,
    records::{self, Change, Op},
};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "diaper_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Wet,
    Dirty,
    Both,
}

/// `pale` covers pale, white and clay-coloured stool (see the stool colour card).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Black,
    Green,
    Yellow,
    Brown,
    Red,
    Pale,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Consistency {
    Watery,
    Seedy,
    Soft,
    Formed,
    Hard,
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Diaper {
    pub id: Uuid,
    pub child_id: Uuid,
    pub at: Ts,
    pub kind: Kind,
    pub color: Option<Color>,
    pub consistency: Option<Consistency>,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

const COLS: &str = "id, child_id, at, kind, color, consistency, note, created_by, created_at, updated_at, deleted_at";
const KIND: &str = "diaper";
const TABLE: &str = "diapers";

pub struct New {
    pub id: Uuid,
    pub child_id: Uuid,
    pub at: Ts,
    pub kind: Kind,
    pub color: Option<Color>,
    pub consistency: Option<Consistency>,
    pub note: Option<String>,
}

pub enum Created {
    New(Diaper),
    /// The id was already used; this is the stored record.
    Existing(Diaper),
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Diaper>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM diapers WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(db)
    .await
}

async fn get_for_update(tx: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Diaper>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM diapers WHERE id = $1 FOR UPDATE"
    )))
    .bind(id)
    .fetch_optional(tx)
    .await
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created> {
    let inserted: Option<Diaper> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO diapers (id, child_id, at, kind, color, consistency, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (id) DO NOTHING RETURNING {COLS}"
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.at)
    .bind(n.kind)
    .bind(n.color)
    .bind(n.consistency)
    .bind(n.note)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    match inserted {
        Some(d) => {
            log(tx, Op::Created, by, None, &d).await?;
            Ok(Created::New(d))
        }
        None => Ok(Created::Existing(
            get(&mut *tx, n.id).await?.expect("conflicting row exists"),
        )),
    }
}

#[derive(Default)]
pub struct Changes {
    pub at: Option<Ts>,
    pub kind: Option<Kind>,
    pub color: Option<Option<Color>>,
    pub consistency: Option<Option<Consistency>>,
    pub note: Option<Option<String>>,
}

pub enum Edit {
    Done(Diaper),
    NotFound,
    /// Someone changed it after `seen`; here's the current record.
    Conflict(Diaper),
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit> {
    let Some(before) = get_for_update(tx, id)
        .await?
        .filter(|d| d.deleted_at.is_none())
    else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut proposed = before.clone();
    if let Some(at) = c.at {
        proposed.at = at;
    }
    if let Some(k) = c.kind {
        proposed.kind = k;
    }
    if let Some(v) = c.color {
        proposed.color = v;
    }
    if let Some(v) = c.consistency {
        proposed.consistency = v;
    }
    if let Some(v) = c.note {
        proposed.note = v;
    }
    let (b, p) = (
        serde_json::to_value(&before).unwrap(),
        serde_json::to_value(&proposed).unwrap(),
    );
    if crate::domain::history::changed_fields(&b, &p).is_empty() {
        return Ok(Edit::Done(before));
    }
    let after: Diaper = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE diapers SET at = $2, kind = $3, color = $4, consistency = $5, note = $6, updated_at = now()
         WHERE id = $1 RETURNING {COLS}"
    )))
    .bind(id)
    .bind(proposed.at)
    .bind(proposed.kind)
    .bind(proposed.color)
    .bind(proposed.consistency)
    .bind(&proposed.note)
    .fetch_one(&mut *tx)
    .await?;
    log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

/// Soft delete. `None` if there's no such record; deleting twice is a no-op.
pub async fn delete(tx: &mut PgConnection, by: Uuid, id: Uuid) -> sqlx::Result<Option<()>> {
    let Some(before) = get_for_update(tx, id).await? else {
        return Ok(None);
    };
    if before.deleted_at.is_some() {
        return Ok(Some(()));
    }
    let after: Diaper = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE diapers SET deleted_at = now(), updated_at = now() WHERE id = $1 RETURNING {COLS}"
    )))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    log(tx, Op::Deleted, by, Some(&before), &after).await?;
    Ok(Some(()))
}

/// Undo a soft delete. Restoring a live record returns it unchanged.
pub async fn restore(tx: &mut PgConnection, by: Uuid, id: Uuid) -> sqlx::Result<Option<Diaper>> {
    let Some(before) = get_for_update(tx, id).await? else {
        return Ok(None);
    };
    if before.deleted_at.is_none() {
        return Ok(Some(before));
    }
    let after: Diaper = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE diapers SET deleted_at = NULL, updated_at = now() WHERE id = $1 RETURNING {COLS}"
    )))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    log(tx, Op::Restored, by, Some(&before), &after).await?;
    Ok(Some(after))
}

/// Live diapers for a child, newest first, before the `(at, id)` cursor.
pub async fn page(
    db: impl PgExecutor<'_>,
    child_id: Uuid,
    from: Option<Ts>,
    to: Option<Ts>,
    before: Option<(Ts, Uuid)>,
    limit: i64,
) -> sqlx::Result<Vec<Diaper>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM diapers
         WHERE child_id = $1 AND deleted_at IS NULL
           AND ($2::timestamptz IS NULL OR at >= $2)
           AND ($3::timestamptz IS NULL OR at < $3)
           AND ($4::timestamptz IS NULL OR (at, id) < ($4, $5))
         ORDER BY at DESC, id DESC LIMIT $6"
    )))
    .bind(child_id)
    .bind(from)
    .bind(to)
    .bind(before.map(|b| b.0))
    .bind(before.map(|b| b.1))
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn latest(db: impl PgExecutor<'_>, child_id: Uuid) -> sqlx::Result<Option<Diaper>> {
    Ok(page(db, child_id, None, None, None, 1)
        .await?
        .into_iter()
        .next())
}

/// Deleted within the trash window, most recent first.
pub async fn trash(db: impl PgExecutor<'_>, days: i64) -> sqlx::Result<Vec<Diaper>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM diapers
         WHERE deleted_at IS NOT NULL AND deleted_at > now() - make_interval(days => $1::int)
         ORDER BY deleted_at DESC"
    )))
    .bind(days)
    .fetch_all(db)
    .await
}

/// Remove for good what was deleted more than `days` ago.
pub async fn purge(db: impl PgExecutor<'_>, days: i64) -> sqlx::Result<u64> {
    Ok(
        sqlx::query(
            "DELETE FROM diapers WHERE deleted_at < now() - make_interval(days => $1::int)",
        )
        .bind(days)
        .execute(db)
        .await?
        .rows_affected(),
    )
}

async fn log(
    tx: &mut PgConnection,
    op: Op,
    by: Uuid,
    before: Option<&Diaper>,
    after: &Diaper,
) -> sqlx::Result<()> {
    let change = Change {
        kind: KIND,
        table: TABLE,
        op,
        by,
        child_id: Some(after.child_id),
        id: after.id,
        before,
        after: Some(after),
    };
    records::written(tx, change).await
}

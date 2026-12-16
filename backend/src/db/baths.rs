//! Baths: when the child was bathed.

use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, unchanged},
    records::Op,
};

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Bath {
    pub id: Uuid,
    pub child_id: Uuid,
    pub bathed_at: Ts,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Bath {
    const TABLE: &'static str = "baths";
    const KIND: &'static str = "bath";
    const COLS: &'static str =
        "id, child_id, bathed_at, note, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "bathed_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
    }
    fn at(&self) -> Ts {
        self.bathed_at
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
    pub bathed_at: Ts,
    pub note: Option<String>,
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created<Bath>> {
    let b: Option<Bath> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO baths (id, child_id, bathed_at, note, created_by)
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (id) DO NOTHING RETURNING {}",
        Bath::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.bathed_at)
    .bind(&n.note)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    match b {
        Some(b) => {
            generic::log(tx, Op::Created, by, None, &b).await?;
            Ok(Created::New(b))
        }
        None => Ok(Created::Existing(
            generic::get(&mut *tx, n.id)
                .await?
                .expect("conflicting row exists"),
        )),
    }
}

/// The newest live bath.
pub async fn latest(db: impl sqlx::PgExecutor<'_>, child: Uuid) -> sqlx::Result<Option<Bath>> {
    Ok(generic::page::<Bath>(db, Some(child), None, None, None, 1)
        .await?
        .into_iter()
        .next())
}

#[derive(Default)]
pub struct Changes {
    pub bathed_at: Option<Ts>,
    pub note: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Bath>> {
    let Some(before) = generic::lock_live::<Bath>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut b = before.clone();
    if let Some(v) = c.bathed_at {
        b.bathed_at = v;
    }
    if let Some(v) = c.note {
        b.note = v;
    }
    if unchanged(&before, &b) {
        return Ok(Edit::Done(before));
    }
    let after: Bath = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE baths SET bathed_at = $2, note = $3, updated_at = now() WHERE id = $1 RETURNING {}",
        Bath::COLS
    )))
    .bind(id)
    .bind(b.bathed_at)
    .bind(&b.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

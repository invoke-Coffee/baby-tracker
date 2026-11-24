//! Sleeps: a timer per child, tagged nap or night from the household window.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, Stopped, is_running_violation, unchanged},
    records::Op,
    settings::Settings,
};
use crate::domain::night;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "sleep_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum SleepKind {
    Nap,
    Night,
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Sleep {
    pub id: Uuid,
    pub child_id: Uuid,
    pub started_at: Ts,
    /// `null` while the sleep timer runs.
    pub ended_at: Option<Ts>,
    pub kind: SleepKind,
    /// Tagged by hand; changing the night window leaves it alone.
    pub kind_overridden: bool,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Sleep {
    const TABLE: &'static str = "sleeps";
    const KIND: &'static str = "sleep";
    const COLS: &'static str = "id, child_id, started_at, ended_at, kind, kind_overridden, note, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "started_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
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

pub fn tag(s: &Settings, started_at: Ts) -> SleepKind {
    let (a, b) = s.window();
    if night::is_night(started_at.0, &s.tz(), a, b) {
        SleepKind::Night
    } else {
        SleepKind::Nap
    }
}

pub struct New {
    pub id: Uuid,
    pub child_id: Uuid,
    pub started_at: Ts,
    pub ended_at: Option<Ts>,
    /// `Some` when tagged by hand.
    pub kind: Option<SleepKind>,
    pub note: Option<String>,
}

pub async fn running(db: impl PgExecutor<'_>, child: Uuid) -> sqlx::Result<Option<Sleep>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM sleeps WHERE child_id = $1 AND ended_at IS NULL AND deleted_at IS NULL",
        Sleep::COLS
    )))
    .bind(child)
    .fetch_optional(db)
    .await
}

/// When the child last woke: the latest end of a finished sleep.
pub async fn last_woke(db: impl PgExecutor<'_>, child: Uuid) -> sqlx::Result<Option<Ts>> {
    sqlx::query_scalar(
        "SELECT max(ended_at) FROM sleeps WHERE child_id = $1 AND deleted_at IS NULL",
    )
    .bind(child)
    .fetch_one(db)
    .await
}

/// Insert a sleep (running when `ended_at` is `None`). The caller owns the
/// transaction; on `Running` it must roll back, since the insert failed.
pub async fn create(
    tx: &mut PgConnection,
    by: Uuid,
    settings: &Settings,
    n: New,
) -> sqlx::Result<Created<Sleep>> {
    let (kind, overridden) = match n.kind {
        Some(k) => (k, true),
        None => (tag(settings, n.started_at), false),
    };
    let res = sqlx::query_as::<_, Sleep>(sqlx::AssertSqlSafe(format!(
        "INSERT INTO sleeps (id, child_id, started_at, ended_at, kind, kind_overridden, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (id) DO NOTHING RETURNING {}",
        Sleep::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.started_at)
    .bind(n.ended_at)
    .bind(kind)
    .bind(overridden)
    .bind(&n.note)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await;
    match res {
        Ok(Some(s)) => {
            generic::log(tx, Op::Created, by, None, &s).await?;
            Ok(Created::New(s))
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

/// Stop the timer. Stopping a finished sleep returns it unchanged, so a
/// queued stop can be resent safely.
pub async fn stop(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    ended_at: Ts,
) -> sqlx::Result<Stopped<Sleep>> {
    let Some(before) = generic::lock_live::<Sleep>(tx, id).await? else {
        return Ok(Stopped::NotFound);
    };
    if before.ended_at.is_some() {
        return Ok(Stopped::Done(before));
    }
    if ended_at < before.started_at {
        return Ok(Stopped::TooEarly);
    }
    let after: Sleep = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE sleeps SET ended_at = $2, updated_at = now() WHERE id = $1 RETURNING {}",
        Sleep::COLS
    )))
    .bind(id)
    .bind(ended_at)
    .fetch_one(&mut *tx)
    .await?;
    // A timer stop is part of the timer, not an edit: an event, no history row.
    super::records::notify(tx, Sleep::KIND, Op::Updated, Some(after.child_id), id).await?;
    let _ = by;
    Ok(Stopped::Done(after))
}

#[derive(Default)]
pub struct Changes {
    pub started_at: Option<Ts>,
    pub ended_at: Option<Ts>,
    /// Tag by hand. `Some(None)` goes back to the automatic tag.
    pub kind: Option<Option<SleepKind>>,
    pub note: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    settings: &Settings,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Sleep>> {
    let Some(before) = generic::lock_live::<Sleep>(tx, id).await? else {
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
                "stop the timer to end a running sleep",
            ));
        }
        p.ended_at = Some(v);
    }
    if let Some(v) = c.note {
        p.note = v;
    }
    match c.kind {
        Some(Some(k)) => {
            p.kind = k;
            p.kind_overridden = true;
        }
        Some(None) => p.kind_overridden = false,
        None => {}
    }
    if !p.kind_overridden {
        p.kind = tag(settings, p.started_at);
    }
    if p.ended_at.is_some_and(|e| e < p.started_at) {
        return Ok(Edit::Invalid("ended_at", "can't be before the start"));
    }
    if unchanged(&before, &p) {
        return Ok(Edit::Done(before));
    }
    let after: Sleep = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE sleeps SET started_at = $2, ended_at = $3, kind = $4, kind_overridden = $5,
           note = $6, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Sleep::COLS
    )))
    .bind(id)
    .bind(p.started_at)
    .bind(p.ended_at)
    .bind(p.kind)
    .bind(p.kind_overridden)
    .bind(&p.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

/// Re-tag every sleep not tagged by hand, after the night window or time zone
/// changed. The same test as `domain::night`, in SQL. Returns how many changed.
pub async fn retag_all(tx: &mut PgConnection, s: &Settings) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "WITH w AS (SELECT $1::text AS tz, $2::time AS a, $3::time AS b),
              t AS (SELECT s.id, (s.started_at AT TIME ZONE w.tz)::time AS t, w.a, w.b
                    FROM sleeps s, w WHERE NOT s.kind_overridden),
              k AS (SELECT id, CASE WHEN (a <= b AND t >= a AND t < b) OR (a > b AND (t >= a OR t < b))
                                    THEN 'night'::sleep_kind ELSE 'nap'::sleep_kind END AS kind FROM t)
         UPDATE sleeps SET kind = k.kind, updated_at = now()
         FROM k WHERE sleeps.id = k.id AND sleeps.kind <> k.kind",
    )
    .bind(&s.time_zone)
    .bind(&s.night_start)
    .bind(&s.night_end)
    .execute(tx)
    .await?
    .rows_affected())
}

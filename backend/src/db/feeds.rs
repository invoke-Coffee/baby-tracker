//! Feeds: a breast-feed timer with side segments, or a finished bottle.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgExecutor, types::Json};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, is_running_violation, unchanged},
    records::{self, Op},
};
use crate::domain::feeding::{self, Refused, Segment, Side};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "feed_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum FeedKind {
    Breast,
    Bottle,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "milk_type", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MilkType {
    BreastMilk,
    Formula,
}

/// A breast feed has `segments` and no bottle fields. A bottle has
/// `amount_ml` (prepared), `milk_type`, optional `leftover_ml`, no segments,
/// and is always finished.
#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Feed {
    pub id: Uuid,
    pub child_id: Uuid,
    pub kind: FeedKind,
    pub started_at: Ts,
    /// `null` while a breast feed runs.
    pub ended_at: Option<Ts>,
    #[sqlx(json)]
    pub segments: Vec<Segment>,
    pub amount_ml: Option<i32>,
    pub leftover_ml: Option<i32>,
    pub milk_type: Option<MilkType>,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Feed {
    const TABLE: &'static str = "feeds";
    const KIND: &'static str = "feed";
    const COLS: &'static str = "id, child_id, kind, started_at, ended_at, segments, amount_ml, leftover_ml, milk_type, note, created_by, created_at, updated_at, deleted_at";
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

pub struct New {
    pub id: Uuid,
    pub child_id: Uuid,
    pub kind: FeedKind,
    pub started_at: Ts,
    pub ended_at: Option<Ts>,
    pub segments: Vec<Segment>,
    pub amount_ml: Option<i32>,
    pub leftover_ml: Option<i32>,
    pub milk_type: Option<MilkType>,
    pub note: Option<String>,
}

fn select(filter: &str) -> String {
    format!(
        "SELECT {} FROM feeds WHERE child_id = $1 AND deleted_at IS NULL {filter}",
        Feed::COLS
    )
}

pub async fn running(db: impl PgExecutor<'_>, child: Uuid) -> sqlx::Result<Option<Feed>> {
    sqlx::query_as(sqlx::AssertSqlSafe(select(
        "AND kind = 'breast' AND ended_at IS NULL",
    )))
    .bind(child)
    .fetch_optional(db)
    .await
}

/// The most recent feed of any kind (time since the last feed counts from it).
pub async fn latest(db: impl PgExecutor<'_>, child: Uuid) -> sqlx::Result<Option<Feed>> {
    sqlx::query_as(sqlx::AssertSqlSafe(select(
        "ORDER BY started_at DESC, id DESC LIMIT 1",
    )))
    .bind(child)
    .fetch_optional(db)
    .await
}

/// The most recent breast feed, for the side suggestion.
pub async fn last_breast(db: impl PgExecutor<'_>, child: Uuid) -> sqlx::Result<Option<Feed>> {
    sqlx::query_as(sqlx::AssertSqlSafe(select(
        "AND kind = 'breast' ORDER BY started_at DESC, id DESC LIMIT 1",
    )))
    .bind(child)
    .fetch_optional(db)
    .await
}

/// Amounts of the last five bottles, most used first, for the presets.
pub async fn bottle_presets(db: impl PgExecutor<'_>, child: Uuid) -> sqlx::Result<Vec<i32>> {
    sqlx::query_scalar(
        "SELECT amount_ml FROM (
           SELECT amount_ml FROM feeds WHERE child_id = $1 AND kind = 'bottle' AND deleted_at IS NULL
           ORDER BY started_at DESC LIMIT 5) last
         GROUP BY amount_ml ORDER BY count(*) DESC, amount_ml",
    )
    .bind(child)
    .fetch_all(db)
    .await
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created<Feed>> {
    let res = sqlx::query_as::<_, Feed>(sqlx::AssertSqlSafe(format!(
        "INSERT INTO feeds (id, child_id, kind, started_at, ended_at, segments, amount_ml, leftover_ml, milk_type, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (id) DO NOTHING RETURNING {}",
        Feed::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.kind)
    .bind(n.started_at)
    .bind(n.ended_at)
    .bind(Json(&n.segments))
    .bind(n.amount_ml)
    .bind(n.leftover_ml)
    .bind(n.milk_type)
    .bind(&n.note)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await;
    match res {
        Ok(Some(f)) => {
            generic::log(tx, Op::Created, by, None, &f).await?;
            Ok(Created::New(f))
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

/// A timer action on a running breast feed.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Switch(Ts),
    Pause(Ts),
    Resume(Side, Ts),
    Stop(Ts),
}

pub enum Acted {
    Done(Feed),
    NotFound,
    /// The feed has already stopped (or is a bottle).
    NotRunning(Feed),
    Refused(Refused),
}

pub async fn act(tx: &mut PgConnection, id: Uuid, action: Action) -> sqlx::Result<Acted> {
    let Some(before) = generic::lock_live::<Feed>(tx, id).await? else {
        return Ok(Acted::NotFound);
    };
    if before.ended_at.is_some() {
        // A repeated stop (say, from the offline queue) is fine.
        return Ok(match action {
            Action::Stop(_) => Acted::Done(before),
            _ => Acted::NotRunning(before),
        });
    }
    let mut segs = before.segments.clone();
    let mut ended_at = None;
    let r = match action {
        Action::Switch(at) => feeding::switch(&mut segs, at),
        Action::Pause(at) => feeding::pause(&mut segs, at),
        Action::Resume(side, at) => feeding::resume(&mut segs, side, at),
        Action::Stop(at) => {
            ended_at = Some(at);
            feeding::stop(&mut segs, before.started_at, at)
        }
    };
    if let Err(e) = r {
        return Ok(Acted::Refused(e));
    }
    if segs == before.segments && ended_at.is_none() {
        return Ok(Acted::Done(before));
    }
    let after: Feed = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE feeds SET segments = $2, ended_at = $3, updated_at = now() WHERE id = $1 RETURNING {}",
        Feed::COLS
    )))
    .bind(id)
    .bind(Json(&segs))
    .bind(ended_at)
    .fetch_one(&mut *tx)
    .await?;
    records::notify(tx, Feed::KIND, Op::Updated, Some(after.child_id), id).await?;
    Ok(Acted::Done(after))
}

#[derive(Default)]
pub struct Changes {
    pub started_at: Option<Ts>,
    pub ended_at: Option<Ts>,
    pub segments: Option<Vec<Segment>>,
    pub amount_ml: Option<i32>,
    pub leftover_ml: Option<Option<i32>>,
    pub milk_type: Option<MilkType>,
    pub note: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Feed>> {
    let Some(before) = generic::lock_live::<Feed>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut p = before.clone();
    let running = before.ended_at.is_none();
    if let Some(v) = c.started_at {
        p.started_at = v;
    }
    if let Some(v) = c.ended_at {
        if running {
            return Ok(Edit::Invalid(
                "ended_at",
                "stop the timer to end a running feed",
            ));
        }
        p.ended_at = Some(v);
    }
    if let Some(v) = c.note {
        p.note = v;
    }
    match p.kind {
        FeedKind::Bottle => {
            if c.segments.is_some() {
                return Ok(Edit::Invalid("segments", "a bottle has no sides"));
            }
            if let Some(v) = c.amount_ml {
                p.amount_ml = Some(v);
            }
            if let Some(v) = c.leftover_ml {
                p.leftover_ml = v;
            }
            if let Some(v) = c.milk_type {
                p.milk_type = Some(v);
            }
            // Moving a bottle's start past its end moves the end with it.
            if c.ended_at.is_none() && p.ended_at.is_some_and(|e| e < p.started_at) {
                p.ended_at = Some(p.started_at);
            }
            if let Err((f, m)) = check_bottle(p.amount_ml, p.leftover_ml) {
                return Ok(Edit::Invalid(f, m));
            }
        }
        FeedKind::Breast => {
            if c.amount_ml.is_some() || c.leftover_ml.is_some() || c.milk_type.is_some() {
                return Ok(Edit::Invalid("amount_ml", "only bottles have amounts"));
            }
            if let Some(v) = c.segments {
                if running {
                    return Ok(Edit::Invalid(
                        "segments",
                        "edit the sides after the feed stops",
                    ));
                }
                p.segments = v;
            }
        }
    }
    if p.ended_at.is_some_and(|e| e < p.started_at) {
        return Ok(Edit::Invalid("ended_at", "can't be before the start"));
    }
    if let Err(m) = feeding::valid(&p.segments, p.started_at, p.ended_at) {
        return Ok(Edit::Invalid("segments", m));
    }
    if unchanged(&before, &p) {
        return Ok(Edit::Done(before));
    }
    let after: Feed = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE feeds SET started_at = $2, ended_at = $3, segments = $4, amount_ml = $5,
           leftover_ml = $6, milk_type = $7, note = $8, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Feed::COLS
    )))
    .bind(id)
    .bind(p.started_at)
    .bind(p.ended_at)
    .bind(Json(&p.segments))
    .bind(p.amount_ml)
    .bind(p.leftover_ml)
    .bind(p.milk_type)
    .bind(&p.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

pub fn check_bottle(
    amount: Option<i32>,
    leftover: Option<i32>,
) -> Result<(), (&'static str, &'static str)> {
    let Some(a) = amount else {
        return Err(("amount_ml", "required for a bottle"));
    };
    if !(1..=1000).contains(&a) {
        return Err(("amount_ml", "between 1 and 1000 ml"));
    }
    if leftover.is_some_and(|l| l < 0 || l > a) {
        return Err(("leftover_ml", "between 0 and the amount prepared"));
    }
    Ok(())
}

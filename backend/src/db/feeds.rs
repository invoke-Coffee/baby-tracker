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
    /// Breast milk and formula in one bottle.
    Mixed,
}

impl MilkType {
    /// What a bottle of these parts holds.
    pub fn of(breast_milk_ml: i32, formula_ml: i32) -> MilkType {
        match (breast_milk_ml, formula_ml) {
            (_, 0) => MilkType::BreastMilk,
            (0, _) => MilkType::Formula,
            _ => MilkType::Mixed,
        }
    }
}

/// A breast feed has `segments` and no bottle fields. A bottle has
/// `breast_milk_ml` and `formula_ml` (prepared), their total `amount_ml`, the
/// `milk_type` they make, optional `leftover_ml`, no segments, and is always
/// finished.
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
    /// Bottle: the total prepared, `breast_milk_ml + formula_ml`.
    pub amount_ml: Option<i32>,
    pub breast_milk_ml: Option<i32>,
    pub formula_ml: Option<i32>,
    /// Bottle: what wasn't drunk, of both kinds together.
    pub leftover_ml: Option<i32>,
    /// Bottle: derived from the two amounts.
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
    const COLS: &'static str = "id, child_id, kind, started_at, ended_at, segments, amount_ml, breast_milk_ml, formula_ml, leftover_ml, milk_type, note, created_by, created_at, updated_at, deleted_at";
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
    /// Bottle: breast milk and formula prepared (checked by `check_bottle`).
    pub parts: Option<(i32, i32)>,
    pub leftover_ml: Option<i32>,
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

/// The most recent bottle, for the bottle form's defaults.
pub async fn last_bottle(db: impl PgExecutor<'_>, child: Uuid) -> sqlx::Result<Option<Feed>> {
    sqlx::query_as(sqlx::AssertSqlSafe(select(
        "AND kind = 'bottle' ORDER BY started_at DESC, id DESC LIMIT 1",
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
        "INSERT INTO feeds (id, child_id, kind, started_at, ended_at, segments, amount_ml, breast_milk_ml, formula_ml, leftover_ml, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT (id) DO NOTHING RETURNING {}",
        Feed::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.kind)
    .bind(n.started_at)
    .bind(n.ended_at)
    .bind(Json(&n.segments))
    .bind(n.parts.map(|(b, f)| b + f))
    .bind(n.parts.map(|(b, _)| b))
    .bind(n.parts.map(|(_, f)| f))
    .bind(n.leftover_ml)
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
    /// Older clients: the total, all of one `milk_type`.
    pub amount_ml: Option<i32>,
    pub milk_type: Option<MilkType>,
    pub breast_milk_ml: Option<i32>,
    pub formula_ml: Option<i32>,
    pub leftover_ml: Option<Option<i32>>,
    pub note: Option<Option<String>>,
}

impl Changes {
    fn has_bottle_fields(&self) -> bool {
        self.amount_ml.is_some()
            || self.milk_type.is_some()
            || self.breast_milk_ml.is_some()
            || self.formula_ml.is_some()
            || self.leftover_ml.is_some()
    }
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
    if let Some(v) = &c.note {
        p.note.clone_from(v);
    }
    match p.kind {
        FeedKind::Bottle => {
            if c.segments.is_some() {
                return Ok(Edit::Invalid("segments", "a bottle has no sides"));
            }
            let parts = (p.breast_milk_ml.unwrap_or(0), p.formula_ml.unwrap_or(0));
            let parts = match edit_parts(parts, &c) {
                Ok(v) => v,
                Err((f, m)) => return Ok(Edit::Invalid(f, m)),
            };
            if let Some(v) = c.leftover_ml {
                p.leftover_ml = v;
            }
            if let Err((f, m)) = check_bottle(parts, p.leftover_ml) {
                return Ok(Edit::Invalid(f, m));
            }
            (p.breast_milk_ml, p.formula_ml) = (Some(parts.0), Some(parts.1));
            p.amount_ml = Some(parts.0 + parts.1);
            p.milk_type = Some(MilkType::of(parts.0, parts.1));
            // Moving a bottle's start past its end moves the end with it.
            if c.ended_at.is_none() && p.ended_at.is_some_and(|e| e < p.started_at) {
                p.ended_at = Some(p.started_at);
            }
        }
        FeedKind::Breast => {
            if c.has_bottle_fields() {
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
            } else if c.started_at.is_some() || c.ended_at.is_some() {
                p.segments = feeding::refit(
                    &p.segments,
                    (before.started_at, before.ended_at),
                    (p.started_at, p.ended_at),
                );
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
           breast_milk_ml = $6, formula_ml = $7, leftover_ml = $8, note = $9, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Feed::COLS
    )))
    .bind(id)
    .bind(p.started_at)
    .bind(p.ended_at)
    .bind(Json(&p.segments))
    .bind(p.amount_ml)
    .bind(p.breast_milk_ml)
    .bind(p.formula_ml)
    .bind(p.leftover_ml)
    .bind(&p.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

type Invalid = (&'static str, &'static str);

const EITHER: Invalid = (
    "amount_ml",
    "give amount_ml and milk_type, or breast_milk_ml and formula_ml, not both",
);

/// A new bottle's breast milk and formula, from either form of the request:
/// the two amounts, or (older clients) a total that is all one `milk_type`.
pub fn bottle_parts(
    amount_ml: Option<i32>,
    milk_type: Option<MilkType>,
    breast_milk_ml: Option<i32>,
    formula_ml: Option<i32>,
) -> Result<(i32, i32), Invalid> {
    if breast_milk_ml.is_some() || formula_ml.is_some() {
        if amount_ml.is_some() || milk_type.is_some() {
            return Err(EITHER);
        }
        return Ok((breast_milk_ml.unwrap_or(0), formula_ml.unwrap_or(0)));
    }
    let a = amount_ml.ok_or(("amount_ml", "required for a bottle"))?;
    match milk_type {
        Some(MilkType::BreastMilk) => Ok((a, 0)),
        Some(MilkType::Formula) => Ok((0, a)),
        Some(MilkType::Mixed) => Err((
            "milk_type",
            "give breast_milk_ml and formula_ml for a mixed bottle",
        )),
        None => Err(("milk_type", "required for a bottle")),
    }
}

/// An edited bottle's parts. A total or a milk type alone keeps the rest of
/// the bottle as it was; a mixed bottle's total can only change by its parts.
fn edit_parts((b, f): (i32, i32), c: &Changes) -> Result<(i32, i32), Invalid> {
    if c.breast_milk_ml.is_some() || c.formula_ml.is_some() {
        if c.amount_ml.is_some() || c.milk_type.is_some() {
            return Err(EITHER);
        }
        return Ok((c.breast_milk_ml.unwrap_or(b), c.formula_ml.unwrap_or(f)));
    }
    if c.amount_ml.is_none() && c.milk_type.is_none() {
        return Ok((b, f));
    }
    let kind = c.milk_type.unwrap_or(MilkType::of(b, f));
    if kind == MilkType::Mixed {
        return Err((
            "amount_ml",
            "this bottle is mixed: give breast_milk_ml and formula_ml",
        ));
    }
    bottle_parts(c.amount_ml.or(Some(b + f)), Some(kind), None, None)
}

pub fn check_bottle((b, f): (i32, i32), leftover: Option<i32>) -> Result<(), Invalid> {
    if b < 0 {
        return Err(("breast_milk_ml", "can't be negative"));
    }
    if f < 0 {
        return Err(("formula_ml", "can't be negative"));
    }
    let a = b + f;
    if !(1..=1000).contains(&a) {
        return Err(("amount_ml", "between 1 and 1000 ml in all"));
    }
    if leftover.is_some_and(|l| l < 0 || l > a) {
        return Err(("leftover_ml", "between 0 and the amount prepared"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_from_either_form() {
        assert_eq!(
            bottle_parts(Some(90), Some(MilkType::Formula), None, None),
            Ok((0, 90))
        );
        assert_eq!(bottle_parts(None, None, Some(60), Some(30)), Ok((60, 30)));
        assert_eq!(bottle_parts(None, None, Some(60), None), Ok((60, 0)));
        assert_eq!(
            bottle_parts(Some(90), None, Some(60), Some(30)),
            Err(EITHER)
        );
        assert!(bottle_parts(Some(90), Some(MilkType::Mixed), None, None).is_err());
        assert!(bottle_parts(Some(90), None, None, None).is_err());
        assert_eq!(MilkType::of(60, 30), MilkType::Mixed);
        assert_eq!(MilkType::of(0, 30), MilkType::Formula);
    }

    #[test]
    fn edits_keep_what_is_not_given() {
        let c = |amount, milk, b, f| Changes {
            amount_ml: amount,
            milk_type: milk,
            breast_milk_ml: b,
            formula_ml: f,
            ..Default::default()
        };
        assert_eq!(
            edit_parts((90, 0), &c(Some(120), None, None, None)),
            Ok((120, 0))
        );
        assert_eq!(
            edit_parts((90, 0), &c(None, Some(MilkType::Formula), None, None)),
            Ok((0, 90))
        );
        assert_eq!(
            edit_parts((60, 30), &c(None, None, None, Some(45))),
            Ok((60, 45))
        );
        assert!(edit_parts((60, 30), &c(Some(120), None, None, None)).is_err());
        assert_eq!(
            edit_parts(
                (60, 30),
                &c(Some(120), Some(MilkType::BreastMilk), None, None)
            ),
            Ok((120, 0))
        );
        assert_eq!(
            check_bottle((0, 0), None),
            Err(("amount_ml", "between 1 and 1000 ml in all"))
        );
        assert!(check_bottle((60, 30), Some(91)).is_err());
    }
}

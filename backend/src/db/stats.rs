//! Numbers for the Trends charts, grouped in SQL by local day (or ISO week)
//! in the household time zone. A local day runs from local midnight to the
//! next, so DST days are 23 or 25 hours long. Deleted records are left out.

use serde::Serialize;
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

/// `days`: one row per local day in [$from, $to], with its UTC bounds and its
/// bucket (the day, or the Monday of its week). Binds: $2 time zone,
/// $3 from, $4 to, $5 bucket ('day' or 'week').
const DAYS: &str = "days AS (
    SELECT CASE WHEN $5 = 'week' THEN date_trunc('week', d)::date ELSE d::date END AS b,
           d AT TIME ZONE $2 AS ds,
           (d + interval '1 day') AT TIME ZONE $2 AS de
    FROM generate_series($3::date::timestamp, $4::date::timestamp, interval '1 day') AS d
)";

/// The resolved range: `to` defaults to today, `from` to six days before it.
#[derive(FromRow)]
pub struct Range {
    pub from: String,
    pub to: String,
    pub days: i32,
}

pub async fn range(
    db: impl PgExecutor<'_>,
    tz: &str,
    from: Option<&str>,
    to: Option<&str>,
) -> sqlx::Result<Range> {
    sqlx::query_as(
        "SELECT to_char(f, 'YYYY-MM-DD') AS from, to_char(t, 'YYYY-MM-DD') AS to, (t - f) + 1 AS days
         FROM (SELECT coalesce($2::date, (now() AT TIME ZONE $1)::date) AS t) x,
              LATERAL (SELECT coalesce($3::date, x.t - 6) AS f) y",
    )
    .bind(tz)
    .bind(to)
    .bind(from)
    .fetch_one(db)
    .await
}

pub struct Query<'a> {
    pub child: Uuid,
    pub tz: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub bucket: &'a str,
}

macro_rules! run {
    ($db:expr, $q:expr, $sql:expr) => {
        sqlx::query_as(sqlx::AssertSqlSafe(format!("WITH {DAYS}, {}", $sql)))
            .bind($q.child)
            .bind($q.tz)
            .bind($q.from)
            .bind($q.to)
            .bind($q.bucket)
            .fetch_all($db)
            .await
    };
}

/// Sleep per bucket, in minutes, split into nap and night. A sleep is cut
/// at local midnight; a running one counts up to now.
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct SleepTotal {
    pub bucket: String,
    pub nap_minutes: i32,
    pub night_minutes: i32,
}

pub async fn sleep_total(db: impl PgExecutor<'_>, q: &Query<'_>) -> sqlx::Result<Vec<SleepTotal>> {
    run!(db, q, "parts AS (
        SELECT days.b, s.kind,
               extract(epoch FROM least(coalesce(s.ended_at, now()), days.de) - greatest(s.started_at, days.ds)) AS secs
        FROM days LEFT JOIN sleeps s
          ON s.child_id = $1 AND s.deleted_at IS NULL
         AND s.started_at < days.de AND coalesce(s.ended_at, now()) > days.ds
    )
    SELECT to_char(b, 'YYYY-MM-DD') AS bucket,
           coalesce(round(sum(secs) FILTER (WHERE kind = 'nap') / 60), 0)::int AS nap_minutes,
           coalesce(round(sum(secs) FILTER (WHERE kind = 'night') / 60), 0)::int AS night_minutes
    FROM parts GROUP BY b ORDER BY b")
}

/// The longest finished sleep, counted in the bucket of the day it started.
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct SleepLongest {
    pub bucket: String,
    pub minutes: Option<i32>,
}

pub async fn sleep_longest(
    db: impl PgExecutor<'_>,
    q: &Query<'_>,
) -> sqlx::Result<Vec<SleepLongest>> {
    run!(
        db,
        q,
        "x AS (
        SELECT days.b, extract(epoch FROM s.ended_at - s.started_at) AS secs
        FROM days LEFT JOIN sleeps s
          ON s.child_id = $1 AND s.deleted_at IS NULL AND s.ended_at IS NOT NULL
         AND s.started_at >= days.ds AND s.started_at < days.de
    )
    SELECT to_char(b, 'YYYY-MM-DD') AS bucket, round(max(secs) / 60)::int AS minutes
    FROM x GROUP BY b ORDER BY b"
    )
}

/// Gaps between feeds, start to start, counted on the later feed's day. The
/// first feed of a range is measured from the feed before it, if any.
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct FeedIntervals {
    pub bucket: String,
    pub feeds: i32,
    pub average_minutes: Option<i32>,
    pub longest_minutes: Option<i32>,
}

pub async fn feed_intervals(
    db: impl PgExecutor<'_>,
    q: &Query<'_>,
) -> sqlx::Result<Vec<FeedIntervals>> {
    run!(db, q, "gaps AS (
        SELECT started_at,
               extract(epoch FROM started_at - lag(started_at) OVER (ORDER BY started_at, id)) AS secs
        FROM feeds WHERE child_id = $1 AND deleted_at IS NULL
    ), x AS (
        SELECT days.b, g.started_at, g.secs
        FROM days LEFT JOIN gaps g ON g.started_at >= days.ds AND g.started_at < days.de
    )
    SELECT to_char(b, 'YYYY-MM-DD') AS bucket, count(started_at)::int AS feeds,
           round(avg(secs) / 60)::int AS average_minutes, round(max(secs) / 60)::int AS longest_minutes
    FROM x GROUP BY b ORDER BY b")
}

/// Every feed's local start, for a time-of-day chart (not bucketed).
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct FeedTime {
    /// Local date, `YYYY-MM-DD`.
    pub day: String,
    /// Minutes after local midnight.
    pub minute: i32,
    pub kind: String,
}

pub async fn feed_times(db: impl PgExecutor<'_>, q: &Query<'_>) -> sqlx::Result<Vec<FeedTime>> {
    run!(db, q, "bounds AS (SELECT min(ds) AS lo, max(de) AS hi FROM days)
    SELECT to_char(f.started_at AT TIME ZONE $2, 'YYYY-MM-DD') AS day,
           (extract(hour FROM f.started_at AT TIME ZONE $2) * 60 + extract(minute FROM f.started_at AT TIME ZONE $2))::int AS minute,
           f.kind::text AS kind
    FROM feeds f, bounds
    WHERE f.child_id = $1 AND f.deleted_at IS NULL AND f.started_at >= bounds.lo AND f.started_at < bounds.hi
    ORDER BY f.started_at")
}

/// What was drunk: bottle millilitres (prepared minus left over) by milk
/// type, a mixed bottle's leftover split in proportion, and minutes at the breast (pauses not counted), by start day.
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct Intake {
    pub bucket: String,
    pub breast_milk_ml: i32,
    pub formula_ml: i32,
    pub breast_minutes: i32,
    /// The feeding guide for the bucket (2.5 fl oz per lb a day, at most 32 fl oz),
    /// from the weight each day: interpolated between weigh-ins, projected along
    /// the WHO percentile after the last. `null` without a weight.
    #[sqlx(skip)]
    pub target_ml: Option<i32>,
}

pub async fn intake(db: impl PgExecutor<'_>, q: &Query<'_>) -> sqlx::Result<Vec<Intake>> {
    run!(db, q, "bottles AS (
        SELECT days.b,
               coalesce(sum(f.breast_milk_ml - coalesce(f.leftover_ml, 0)::numeric * f.breast_milk_ml / f.amount_ml), 0) AS bm,
               coalesce(sum(f.formula_ml - coalesce(f.leftover_ml, 0)::numeric * f.formula_ml / f.amount_ml), 0) AS fm
        FROM days LEFT JOIN feeds f
          ON f.child_id = $1 AND f.deleted_at IS NULL AND f.kind = 'bottle'
         AND f.started_at >= days.ds AND f.started_at < days.de
        GROUP BY days.b
    ), segs AS (
        SELECT f.started_at,
               extract(epoch FROM coalesce((e->>'ended_at')::timestamptz, now()) - (e->>'started_at')::timestamptz) AS secs
        FROM feeds f, jsonb_array_elements(f.segments) e
        WHERE f.child_id = $1 AND f.deleted_at IS NULL AND f.kind = 'breast'
    ), breast AS (
        SELECT days.b, coalesce(sum(segs.secs), 0) AS secs
        FROM days LEFT JOIN segs ON segs.started_at >= days.ds AND segs.started_at < days.de
        GROUP BY days.b
    )
    SELECT to_char(b, 'YYYY-MM-DD') AS bucket, bm::int AS breast_milk_ml, fm::int AS formula_ml,
           round(breast.secs / 60)::int AS breast_minutes
    FROM bottles JOIN breast USING (b) ORDER BY b")
}

/// Diapers per bucket. "Both" counts as wet and as dirty.
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct Diapers {
    pub bucket: String,
    pub wet: i32,
    pub dirty: i32,
    pub total: i32,
}

pub async fn diapers(db: impl PgExecutor<'_>, q: &Query<'_>) -> sqlx::Result<Vec<Diapers>> {
    run!(
        db,
        q,
        "x AS (
        SELECT days.b, d.id, d.kind
        FROM days LEFT JOIN diapers d
          ON d.child_id = $1 AND d.deleted_at IS NULL AND d.at >= days.ds AND d.at < days.de
    )
    SELECT to_char(b, 'YYYY-MM-DD') AS bucket,
           count(id) FILTER (WHERE kind IN ('wet', 'both'))::int AS wet,
           count(id) FILTER (WHERE kind IN ('dirty', 'both'))::int AS dirty,
           count(id)::int AS total
    FROM x GROUP BY b ORDER BY b"
    )
}

/// Pumping per bucket, for the whole household (pumps have no child, so the
/// child in the path only checks access). A pump counts on the day it started,
/// once it has ended. `stash_ml` is the milk stash at the end of the bucket,
/// as on the stash page (never below zero).
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct Pumping {
    pub bucket: String,
    pub sessions: i32,
    pub left_ml: i32,
    pub right_ml: i32,
    /// Pumps logged as one total, without the sides.
    pub unsplit_ml: i32,
    pub stash_ml: i32,
}

pub async fn pumping(db: impl PgExecutor<'_>, q: &Query<'_>) -> sqlx::Result<Vec<Pumping>> {
    run!(
        db,
        q,
        format!(
            "p AS (
        SELECT days.b, pu.id, pu.left_ml, pu.right_ml, pu.total_ml
        FROM days LEFT JOIN pumps pu
          ON pu.deleted_at IS NULL AND pu.ended_at IS NOT NULL
         AND pu.started_at >= days.ds AND pu.started_at < days.de
         -- Pumps belong to the household; this only gives $1 (the child) a type.
         AND $1::uuid IS NOT NULL
    ), ends AS (SELECT b, max(de) AS e FROM days GROUP BY b),
    changes AS ({changes})
    SELECT to_char(p.b, 'YYYY-MM-DD') AS bucket,
           count(p.id)::int AS sessions,
           coalesce(sum(p.left_ml), 0)::int AS left_ml,
           coalesce(sum(p.right_ml), 0)::int AS right_ml,
           coalesce(sum(p.total_ml), 0)::int AS unsplit_ml,
           coalesce((SELECT level_ml FROM changes c WHERE c.at < ends.e ORDER BY c.at DESC, c.id DESC LIMIT 1), 0) AS stash_ml
    FROM p JOIN ends USING (b)
    GROUP BY p.b, ends.e ORDER BY p.b",
            changes = super::stash::levels()
        )
    )
}

/// Every temperature in the range (not bucketed).
#[derive(Serialize, FromRow, utoipa::ToSchema, Debug, PartialEq)]
pub struct TemperaturePoint {
    pub taken_at: super::Ts,
    pub temp_cc: i32,
    pub method: String,
}

pub async fn temperature(
    db: impl PgExecutor<'_>,
    q: &Query<'_>,
) -> sqlx::Result<Vec<TemperaturePoint>> {
    run!(db, q, "bounds AS (SELECT min(ds) AS lo, max(de) AS hi FROM days)
    SELECT t.taken_at, t.temp_cc, t.method::text AS method
    FROM temperatures t, bounds
    WHERE t.child_id = $1 AND t.deleted_at IS NULL AND t.taken_at >= bounds.lo AND t.taken_at < bounds.hi
    ORDER BY t.taken_at")
}

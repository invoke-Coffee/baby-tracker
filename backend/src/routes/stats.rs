//! `GET /children/{id}/stats/{metric}`: the Trends charts' data.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::children::get_child;
use crate::{
    AppState,
    db::{
        self,
        stats::{
            Diapers, FeedIntervals, FeedTime, Intake, Pumping, SleepLongest, SleepTotal,
            TemperaturePoint,
        },
    },
    db::{
        children::Child,
        measurements::{Measurement, MeasurementType},
    },
    domain::growth::{Weighed, daily_target_ml, weight_on},
    error::{AppError, ErrorBody, invalid},
};

/// Up to two years in one request.
const MAX_DAYS: i32 = 731;

#[derive(Deserialize, Serialize, Clone, Copy, Default, utoipa::ToSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Bucket {
    #[default]
    Day,
    /// ISO weeks; a bucket is named by its Monday.
    Week,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct StatsQuery {
    /// First local day, `YYYY-MM-DD`. Defaults to six days before `to`.
    pub from: Option<String>,
    /// Last local day, `YYYY-MM-DD`, included. Defaults to today.
    pub to: Option<String>,
    pub bucket: Option<Bucket>,
}

/// One metric over a range of local days in the household time zone.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Series<T> {
    pub from: String,
    pub to: String,
    pub bucket: Bucket,
    pub time_zone: String,
    pub items: Vec<T>,
}

fn date(field: &'static str, v: &Option<String>) -> Result<(), AppError> {
    match v {
        Some(s) if s.len() != 10 || s.parse::<jiff::civil::Date>().is_err() => {
            Err(invalid(field, "a date like 2026-11-24"))
        }
        _ => Ok(()),
    }
}

async fn series<T, F, Fut>(
    state: &AppState,
    child: Uuid,
    q: StatsQuery,
    run: F,
) -> Result<Json<Series<T>>, AppError>
where
    F: FnOnce(sqlx::PgPool, Uuid, String, String, String, &'static str) -> Fut,
    Fut: Future<Output = sqlx::Result<Vec<T>>>,
{
    get_child(state, child).await?;
    date("from", &q.from)?;
    date("to", &q.to)?;
    let settings = db::settings::get(&state.pool).await?;
    let tz = settings.time_zone.clone();
    let r = db::stats::range(&state.pool, &tz, q.from.as_deref(), q.to.as_deref()).await?;
    if r.days < 1 {
        return Err(invalid("from", "must be on or before to"));
    }
    if r.days > MAX_DAYS {
        return Err(invalid("from", "at most two years at a time"));
    }
    let bucket = q.bucket.unwrap_or_default();
    let b = if bucket == Bucket::Week {
        "week"
    } else {
        "day"
    };
    let items = run(
        state.pool.clone(),
        child,
        tz.clone(),
        r.from.clone(),
        r.to.clone(),
        b,
    )
    .await?;
    Ok(Json(Series {
        from: r.from,
        to: r.to,
        bucket,
        time_zone: tz,
        items,
    }))
}

macro_rules! metric {
    ($name:ident, $path:literal, $op:literal, $ty:ty, $doc:literal) => {
        #[doc = $doc]
        #[utoipa::path(operation_id = $op, get, path = $path, params(("id" = Uuid, Path), StatsQuery),
            security(("session" = [])), responses((status = 200, body = Series<$ty>), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
        pub async fn $name(
            State(state): State<AppState>,
            Path(id): Path<Uuid>,
            Query(q): Query<StatsQuery>,
        ) -> Result<Json<Series<$ty>>, AppError> {
            series(&state, id, q, |pool, child, tz, from, to, bucket| async move {
                let q = db::stats::Query { child, tz: &tz, from: &from, to: &to, bucket };
                db::stats::$name(&pool, &q).await
            })
            .await
        }
    };
}

metric!(
    sleep_total,
    "/api/v1/children/{id}/stats/sleep-total",
    "stats_sleep_total",
    SleepTotal,
    "Sleep per day or week, nap and night, cut at local midnight."
);
metric!(
    sleep_longest,
    "/api/v1/children/{id}/stats/sleep-longest",
    "stats_sleep_longest",
    SleepLongest,
    "The longest finished sleep, on the day it started."
);
metric!(
    feed_intervals,
    "/api/v1/children/{id}/stats/feed-intervals",
    "stats_feed_intervals",
    FeedIntervals,
    "Average and longest time between feeds, start to start."
);
metric!(
    feed_times,
    "/api/v1/children/{id}/stats/feed-times",
    "stats_feed_times",
    FeedTime,
    "Each feed's local start time, for a time-of-day chart."
);
/// Bottle millilitres drunk by milk type, minutes at the breast, and the
/// feeding guide's target from the child's weight.
#[utoipa::path(operation_id = "stats_intake", get, path = "/api/v1/children/{id}/stats/intake", params(("id" = Uuid, Path), StatsQuery),
    security(("session" = [])), responses((status = 200, body = Series<Intake>), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn intake(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(q): Query<StatsQuery>,
) -> Result<Json<Series<Intake>>, AppError> {
    let child = get_child(&state, id).await?;
    let weights = db::measurements::all(&state.pool, id, Some(MeasurementType::WeightG)).await?;
    series(
        &state,
        id,
        q,
        |pool, child_id, tz, from, to, bucket| async move {
            let q = db::stats::Query {
                child: child_id,
                tz: &tz,
                from: &from,
                to: &to,
                bucket,
            };
            let mut items = db::stats::intake(&pool, &q).await?;
            let targets = targets(&child, &weights, &tz, &from, &to, bucket == "week");
            for i in &mut items {
                i.target_ml = targets.get(&i.bucket).map(|ml| ml.round() as i32);
            }
            Ok(items)
        },
    )
    .await
}

/// The feeding guide's target per bucket (keyed like the buckets), summed
/// over the bucket's days from birth on. Empty without a weight.
fn targets(
    child: &Child,
    weights: &[Measurement],
    tz: &str,
    from: &str,
    to: &str,
    weeks: bool,
) -> std::collections::HashMap<String, f64> {
    let mut out = std::collections::HashMap::new();
    let tz = jiff::tz::TimeZone::get(tz).unwrap_or(jiff::tz::TimeZone::UTC);
    let day = |t: db::Ts| t.0.to_zoned_datetime(tz.clone()).date();
    let born = day(child.born_at);
    let age = |d: jiff::civil::Date| d.duration_since(born).as_hours() / 24;
    let weighed: Vec<Weighed> = weights
        .iter()
        .map(|m| Weighed {
            age_days: age(day(m.measured_at)),
            kg: MeasurementType::WeightG.to_who(f64::from(m.value)),
        })
        .collect();
    let (Ok(mut d), Ok(to)) = (
        from.parse::<jiff::civil::Date>(),
        to.parse::<jiff::civil::Date>(),
    ) else {
        return out;
    };
    while d <= to {
        let a = age(d);
        if a >= 0 {
            let Some(kg) = weight_on(&weighed, a, child.sex, child.gestational_age_days) else {
                return out;
            };
            let key = if weeks {
                d.checked_sub(
                    jiff::Span::new().days(i64::from(d.weekday().to_monday_zero_offset())),
                )
                .unwrap_or(d)
            } else {
                d
            };
            *out.entry(key.to_string()).or_insert(0.0) += daily_target_ml(kg);
        }
        let Ok(next) = d.tomorrow() else { break };
        d = next;
    }
    out
}
metric!(
    diapers,
    "/api/v1/children/{id}/stats/diapers",
    "stats_diapers",
    Diapers,
    "Wet and dirty diapers."
);
metric!(
    temperature,
    "/api/v1/children/{id}/stats/temperature",
    "stats_temperature",
    TemperaturePoint,
    "Every temperature reading in the range, not bucketed."
);
metric!(
    pumping,
    "/api/v1/children/{id}/stats/pumping",
    "stats_pumping",
    Pumping,
    "Pumping for the household: sessions and amounts per bucket, and the milk stash at the end of each."
);

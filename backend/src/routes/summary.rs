//! The visit summary: what a doctor usually asks about, for the last 24 to 72 hours.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use super::children::get_child;
use crate::{
    AppState,
    db::{self, Ts, measurements::Measurement},
    error::{AppError, ErrorBody, invalid},
};

#[derive(Deserialize, utoipa::IntoParams)]
pub struct SummaryQuery {
    /// 24 to 72; defaults to 48.
    pub hours: Option<i64>,
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct FeedSummary {
    pub breast_count: i64,
    pub breast_minutes: i64,
    pub bottle_count: i64,
    /// Drunk: prepared minus left over.
    pub bottle_drunk_ml: i64,
    pub breast_milk_drunk_ml: i64,
    pub formula_drunk_ml: i64,
    /// The longest gap between the starts of two feeds, in minutes.
    pub longest_gap_minutes: Option<i64>,
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct DiaperSummary {
    /// Wet or both.
    pub wet: i64,
    /// Dirty or both.
    pub dirty: i64,
    pub total: i64,
    /// Stool colours that need a call to the doctor (pale, red, black), as logged.
    pub warning_colors: Vec<String>,
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct SleepSummary {
    /// Minutes asleep inside the window (a sleep that crosses its edge counts in part).
    pub total_minutes: i64,
    pub longest_minutes: Option<i64>,
    pub count: i64,
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct DoseLine {
    pub given_at: Ts,
    pub medication: String,
    pub dose: f64,
    pub dose_unit: String,
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct TemperatureLine {
    pub taken_at: Ts,
    /// Hundredths of a degree Celsius.
    pub temp_cc: i32,
    pub method: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Summary {
    pub child_name: String,
    pub born_at: Ts,
    pub from: Ts,
    pub to: Ts,
    pub hours: i64,
    pub feeds: FeedSummary,
    pub diapers: DiaperSummary,
    pub sleep: SleepSummary,
    pub doses: Vec<DoseLine>,
    pub temperatures: Vec<TemperatureLine>,
    /// The newest weight, length and head, whenever they were taken.
    pub latest_measurements: Vec<Measurement>,
}

#[utoipa::path(operation_id = "summary_child", get, path = "/api/v1/children/{id}/summary", params(("id" = Uuid, Path), SummaryQuery), security(("session" = [])),
    responses((status = 200, body = Summary), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn summary(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(q): Query<SummaryQuery>,
) -> Result<Json<Summary>, AppError> {
    let child = get_child(&state, id).await?;
    let hours = q.hours.unwrap_or(48);
    if !(24..=72).contains(&hours) {
        return Err(invalid("hours", "24 to 72"));
    }
    let to = Ts::now();
    let from = Ts(to.0 - jiff::SignedDuration::from_hours(hours));
    let p = &state.pool;
    let feeds = sqlx::query_as::<_, FeedSummary>(
        "WITH f AS (SELECT * FROM feeds WHERE child_id = $1 AND deleted_at IS NULL AND ended_at IS NOT NULL AND started_at >= $2 AND started_at < $3),
              starts AS (SELECT started_at, lag(started_at) OVER (ORDER BY started_at) AS prev FROM feeds
                         WHERE child_id = $1 AND deleted_at IS NULL AND started_at >= $2 AND started_at < $3)
         SELECT count(*) FILTER (WHERE kind = 'breast') AS breast_count,
                coalesce((SELECT round(sum(extract(epoch FROM (s->>'ended_at')::timestamptz - (s->>'started_at')::timestamptz)) / 60)::int8
                          FROM f, jsonb_array_elements(f.segments) s WHERE f.kind = 'breast'), 0) AS breast_minutes,
                count(*) FILTER (WHERE kind = 'bottle') AS bottle_count,
                coalesce(sum(amount_ml - coalesce(leftover_ml, 0)) FILTER (WHERE kind = 'bottle'), 0)::int8 AS bottle_drunk_ml,
                round(coalesce(sum(breast_milk_ml - coalesce(leftover_ml, 0)::numeric * breast_milk_ml / amount_ml), 0))::int8 AS breast_milk_drunk_ml,
                -- What's left of the drunk total, so the two parts add up to it.
                (coalesce(sum(amount_ml - coalesce(leftover_ml, 0)) FILTER (WHERE kind = 'bottle'), 0)
                 - round(coalesce(sum(breast_milk_ml - coalesce(leftover_ml, 0)::numeric * breast_milk_ml / amount_ml), 0)))::int8 AS formula_drunk_ml,
                (SELECT round(max(extract(epoch FROM started_at - prev)) / 60)::int8 FROM starts) AS longest_gap_minutes
         FROM f",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .fetch_one(p)
    .await?;
    let diapers = sqlx::query_as::<_, DiaperSummary>(
        "SELECT count(*) FILTER (WHERE kind IN ('wet', 'both')) AS wet,
                count(*) FILTER (WHERE kind IN ('dirty', 'both')) AS dirty,
                count(*) AS total,
                coalesce(array_agg(DISTINCT color) FILTER (WHERE color IN ('pale', 'red', 'black')), '{}') AS warning_colors
         FROM diapers WHERE child_id = $1 AND deleted_at IS NULL AND at >= $2 AND at < $3",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .fetch_one(p)
    .await?;
    let sleep = sqlx::query_as::<_, SleepSummary>(
        "WITH s AS (SELECT greatest(started_at, $2) AS a, least(coalesce(ended_at, now()), $3) AS b FROM sleeps
                    WHERE child_id = $1 AND deleted_at IS NULL AND started_at < $3 AND coalesce(ended_at, now()) > $2)
         SELECT coalesce(round(sum(extract(epoch FROM b - a)) / 60), 0)::int8 AS total_minutes,
                round(max(extract(epoch FROM b - a)) / 60)::int8 AS longest_minutes, count(*) AS count FROM s",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .fetch_one(p)
    .await?;
    let doses = sqlx::query_as::<_, DoseLine>(
        "SELECT x.given_at, m.name AS medication, x.dose::float8 AS dose, m.dose_unit FROM medication_doses x JOIN medications m ON m.id = x.medication_id
         WHERE x.child_id = $1 AND x.deleted_at IS NULL AND x.given_at >= $2 AND x.given_at < $3 ORDER BY x.given_at",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .fetch_all(p)
    .await?;
    let temperatures = sqlx::query_as::<_, TemperatureLine>(
        "SELECT taken_at, temp_cc, method::text FROM temperatures WHERE child_id = $1 AND deleted_at IS NULL AND taken_at >= $2 AND taken_at < $3 ORDER BY taken_at",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .fetch_all(p)
    .await?;
    use db::generic::Record;
    let latest_measurements = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT ON (type) {} FROM measurements WHERE child_id = $1 AND deleted_at IS NULL ORDER BY type, measured_at DESC",
        Measurement::COLS
    )))
    .bind(id)
    .fetch_all(p)
    .await?;
    Ok(Json(Summary {
        child_name: child.name,
        born_at: child.born_at,
        from,
        to,
        hours,
        feeds,
        diapers,
        sleep,
        doses,
        temperatures,
        latest_measurements,
    }))
}

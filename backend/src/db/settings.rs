//! Household settings: one row.

use jiff::{civil::Time, tz::TimeZone};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgExecutor};

use super::Ts;
use crate::domain::feeding::SideRule;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WeightUnit {
    Kg,
    G,
    LbOz,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LengthUnit {
    Cm,
    In,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VolumeUnit {
    Ml,
    Oz,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TempUnit {
    C,
    F,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Units {
    pub weight: WeightUnit,
    pub length: LengthUnit,
    pub volume: VolumeUnit,
    pub temperature: TempUnit,
}

/// After this long a running timer shows "Still going?".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TimerLimits {
    pub feed: i32,
    pub pump: i32,
    pub nap: i32,
    pub night: i32,
}

/// What the household tracks. A switched-off feature hides its buttons,
/// cards and charts; records already logged stay on the timeline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Features {
    pub milk_stash: bool,
    pub medications: bool,
    pub milestones: bool,
    /// Missing means on: settings saved before these switches existed.
    #[serde(default = "on")]
    #[schema(required = true)]
    pub breastfeeding: bool,
    #[serde(default = "on")]
    #[schema(required = true)]
    pub bottles: bool,
    #[serde(default = "on")]
    #[schema(required = true)]
    pub pumping: bool,
    #[serde(default = "on")]
    #[schema(required = true)]
    pub sleep: bool,
    #[serde(default = "on")]
    #[schema(required = true)]
    pub diapers: bool,
    #[serde(default = "on")]
    #[schema(required = true)]
    pub baths: bool,
}

fn on() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Settings {
    /// IANA name, e.g. `America/Toronto`. Days in charts and the night window
    /// are read on this clock.
    pub time_zone: String,
    /// `HH:MM`, wall clock. A sleep starting in `[night_start, night_end)` is a night.
    pub night_start: String,
    pub night_end: String,
    #[sqlx(json)]
    pub units: Units,
    #[sqlx(try_from = "String")]
    pub side_suggestion: SideRule,
    #[sqlx(json)]
    pub timer_limits_minutes: TimerLimits,
    #[sqlx(json)]
    pub features: Features,
    pub updated_at: Ts,
}

impl TryFrom<String> for SideRule {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        serde_json::from_value(serde_json::Value::String(s)).map_err(|e| e.to_string())
    }
}

impl Settings {
    pub fn tz(&self) -> TimeZone {
        TimeZone::get(&self.time_zone).unwrap_or(TimeZone::UTC)
    }
    pub fn window(&self) -> (Time, Time) {
        let p = |s: &str| s.parse::<Time>().unwrap_or_default();
        (p(&self.night_start), p(&self.night_end))
    }
}

const COLS: &str = "time_zone, to_char(night_start, 'HH24:MI') AS night_start,
    to_char(night_end, 'HH24:MI') AS night_end, units, side_suggestion,
    timer_limits_minutes, features, updated_at";

pub async fn get(db: impl PgExecutor<'_>) -> sqlx::Result<Settings> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM household_settings"
    )))
    .fetch_one(db)
    .await
}

pub async fn save(tx: &mut PgConnection, s: &Settings) -> sqlx::Result<Settings> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE household_settings SET time_zone = $1, night_start = $2::time, night_end = $3::time,
           units = $4, side_suggestion = $5, timer_limits_minutes = $6, features = $7,
           updated_at = now()
         RETURNING {COLS}"
    )))
    .bind(&s.time_zone)
    .bind(&s.night_start)
    .bind(&s.night_end)
    .bind(sqlx::types::Json(&s.units))
    .bind(s.side_suggestion.as_str())
    .bind(sqlx::types::Json(&s.timer_limits_minutes))
    .bind(sqlx::types::Json(&s.features))
    .fetch_one(tx)
    .await
}

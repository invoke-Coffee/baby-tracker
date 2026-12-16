use axum::{Extension, Json, extract::State};
use jiff::{civil::Time, tz::TimeZone};
use serde::Deserialize;
use serde_json::json;

use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self,
        settings::{Features, Settings, TimerLimits, Units},
    },
    domain::feeding::SideRule,
    error::{AppError, ErrorBody, invalid},
    extract::{ApiJson, ClientIp},
};

/// Only the fields present change.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateSettings {
    /// The `updated_at` the change was made against. When given and the
    /// settings have changed since, the answer is 409 `edit_conflict`.
    pub updated_at: Option<db::Ts>,
    pub time_zone: Option<String>,
    /// `HH:MM`.
    pub night_start: Option<String>,
    pub night_end: Option<String>,
    pub units: Option<Units>,
    pub side_suggestion: Option<SideRule>,
    pub timer_limits_minutes: Option<TimerLimits>,
    pub features: Option<Features>,
}

fn hhmm(field: &str, s: &str) -> Result<String, AppError> {
    let t: Time = s.parse().map_err(|_| invalid(field, "a time like 19:00"))?;
    Ok(format!("{:02}:{:02}", t.hour(), t.minute()))
}

#[utoipa::path(operation_id = "settings_get", get, path = "/api/v1/settings", security(("session" = [])), responses((status = 200, body = Settings)))]
pub async fn get(State(state): State<AppState>) -> Result<Json<Settings>, AppError> {
    Ok(Json(db::settings::get(&state.pool).await?))
}

/// Change household settings (admins only). Changing the night window or the
/// time zone re-tags past sleeps that weren't tagged by hand.
#[utoipa::path(operation_id = "settings_update", patch, path = "/api/v1/settings", request_body = UpdateSettings, security(("session" = [])),
    responses((status = 200, body = Settings), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    ApiJson(b): ApiJson<UpdateSettings>,
) -> Result<Json<Settings>, AppError> {
    me.require_admin()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT 1 FROM household_settings FOR UPDATE")
        .execute(&mut *tx)
        .await?;
    let old = db::settings::get(&mut *tx).await?;
    if b.updated_at.is_some_and(|seen| seen != old.updated_at) {
        return Err(super::record::conflict(old));
    }
    let mut s = old.clone();
    if let Some(tz) = b.time_zone {
        TimeZone::get(&tz)
            .map_err(|_| invalid("time_zone", "an IANA time zone, like America/Toronto"))?;
        s.time_zone = tz;
    }
    if let Some(v) = b.night_start {
        s.night_start = hhmm("night_start", &v)?;
    }
    if let Some(v) = b.night_end {
        s.night_end = hhmm("night_end", &v)?;
    }
    if let Some(v) = b.units {
        s.units = v;
    }
    if let Some(v) = b.side_suggestion {
        s.side_suggestion = v;
    }
    if let Some(v) = b.timer_limits_minutes {
        if [v.feed, v.pump, v.nap, v.night]
            .iter()
            .any(|m| !(1..=1440).contains(m))
        {
            return Err(invalid(
                "timer_limits_minutes",
                "each between 1 and 1440 minutes",
            ));
        }
        s.timer_limits_minutes = v;
    }
    if let Some(v) = b.features {
        s.features = v;
    }
    let saved = db::settings::save(&mut tx, &s).await?;
    let retag = old.time_zone != saved.time_zone
        || old.night_start != saved.night_start
        || old.night_end != saved.night_end;
    let retagged = if retag {
        db::sleeps::retag_all(&mut tx, &saved).await?
    } else {
        0
    };
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "settings_changed",
        json!({ "before": old, "after": saved, "sleeps_retagged": retagged }),
    )
    .await?;
    sqlx::query("SELECT pg_notify('changes', $1)")
        .bind(json!({ "type": "settings.updated", "child_id": null, "id": null }).to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(saved))
}

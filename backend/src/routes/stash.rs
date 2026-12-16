//! The milk stash (household): the total and recent changes, and manual adjustments.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::record::{self, not_future};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        stash::{Adjustment, Change},
    },
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Stash {
    /// What should be in the fridge and freezer, in ml.
    pub total_ml: i64,
    /// The newest 50 changes, newest first.
    pub changes: Vec<Change>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Adjust {
    pub id: Option<Uuid>,
    /// Negative for milk thrown out; positive for milk found or a correction.
    pub delta_ml: i32,
    pub reason: String,
    /// Defaults to now.
    pub at: Option<Ts>,
}

async fn enabled(state: &AppState) -> Result<(), AppError> {
    // The stash is filled by pumping: off with it.
    let f = db::settings::get(&state.pool).await?.features;
    if f.milk_stash && f.pumping {
        Ok(())
    } else {
        Err(AppError::FeatureDisabled)
    }
}

#[utoipa::path(operation_id = "stash_get", get, path = "/api/v1/milk-stash", security(("session" = [])),
    responses((status = 200, body = Stash), (status = 404, body = ErrorBody, description = "feature_disabled")))]
pub async fn get(State(state): State<AppState>) -> Result<Json<Stash>, AppError> {
    enabled(&state).await?;
    let (total_ml, changes) = tokio::try_join!(
        db::stash::total(&state.pool),
        db::stash::recent(&state.pool, 50)
    )?;
    Ok(Json(Stash { total_ml, changes }))
}

/// Add or subtract milk by hand.
#[utoipa::path(operation_id = "stash_adjust", post, path = "/api/v1/milk-stash/adjust", request_body = Adjust, security(("session" = [])), responses(
    (status = 201, body = Adjustment), (status = 200, body = Adjustment, description = "Already made with this id"),
    (status = 404, body = ErrorBody, description = "feature_disabled"), (status = 422, body = ErrorBody)))]
pub async fn adjust(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(b): ApiJson<Adjust>,
) -> Result<(StatusCode, Json<Adjustment>), AppError> {
    enabled(&state).await?;
    if b.delta_ml == 0 || b.delta_ml.unsigned_abs() > 50_000 {
        return Err(invalid("delta_ml", "between -50000 and 50000, not 0"));
    }
    let reason = b.reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(invalid("reason", "1 to 200 characters"));
    }
    let at = not_future("at", b.at.unwrap_or_else(Ts::now))?;
    let mut tx = state.pool.begin().await?;
    let res = db::stash::adjust(
        &mut tx,
        me.user.id,
        b.id.unwrap_or_else(Uuid::new_v4),
        at,
        b.delta_ml,
        reason,
    )
    .await?;
    record::created(tx, res, |_| true, || async { Ok(None) }).await
}

#[utoipa::path(operation_id = "stash_delete", delete, path = "/api/v1/milk-stash/adjustments/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Adjustment>(&state, &me, id).await
}

#[utoipa::path(operation_id = "stash_restore", post, path = "/api/v1/milk-stash/adjustments/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Adjustment), (status = 404, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Adjustment>, AppError> {
    record::restore::<Adjustment>(&state, &me, id).await
}

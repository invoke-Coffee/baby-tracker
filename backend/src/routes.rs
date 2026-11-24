//! HTTP routes. Handlers stay thin.

use axum::{Json, Router, extract::State, routing::get};
use serde::Serialize;
use utoipa::OpenApi;

use crate::{AppState, error::AppError};

#[derive(OpenApi)]
#[openapi(
    info(title = "Baby Tracker API"),
    paths(healthz, version),
    components(schemas(Health, Version, crate::error::ErrorBody))
)]
pub struct ApiDoc;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Health {
    pub status: &'static str,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Version {
    /// Semantic version of the running build.
    pub version: &'static str,
    /// Git commit the image was built from, or `dev`.
    pub commit: &'static str,
}

pub const VERSION: Version = Version {
    version: env!("CARGO_PKG_VERSION"),
    commit: match option_env!("GIT_SHA") {
        Some(s) => s,
        None => "dev",
    },
};

/// Liveness and database check. Needs no session.
#[utoipa::path(get, path = "/healthz", responses(
    (status = 200, body = Health),
    (status = 503, body = crate::error::ErrorBody),
))]
pub async fn healthz(State(state): State<AppState>) -> Result<Json<Health>, AppError> {
    sqlx::query("SELECT 1")
        .execute(&state.pool)
        .await
        .map_err(AppError::DatabaseUnavailable)?;
    Ok(Json(Health { status: "ok" }))
}

/// The running build's version.
#[utoipa::path(get, path = "/api/v1/version", responses((status = 200, body = Version)))]
pub async fn version() -> Json<Version> {
    Json(VERSION)
}

async fn api_not_found() -> AppError {
    AppError::NotFound
}

pub fn api() -> Router<AppState> {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/version", get(version))
        .route("/api/{*rest}", axum::routing::any(api_not_found))
}

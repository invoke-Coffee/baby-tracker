//! HTTP routes. Handlers stay thin: parse, call `db`/`auth`, return.

pub mod auth;
pub mod children;
pub mod diapers;
pub mod page;
pub mod timeline;
pub mod users;

use axum::{
    Json, Router,
    extract::State,
    middleware,
    routing::{any, delete, get, patch, post},
};
use serde::Serialize;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{ApiKey, ApiKeyValue, SecurityScheme},
};

use crate::{AppState, auth as authn, error::AppError};

/// Operations reachable without a session. Everything else must answer 401
/// without one; `tests/integration.rs` walks the spec to check that.
pub const PUBLIC: &[(&str, &str)] = &[
    ("get", "/healthz"),
    ("get", "/api/v1/version"),
    ("post", "/api/v1/auth/login"),
];

#[derive(OpenApi)]
#[openapi(
    info(title = "Baby Tracker API"),
    modifiers(&SessionCookie),
    paths(
        healthz, version,
        auth::login, auth::logout, auth::me, auth::sessions, auth::delete_session, auth::revoke_others,
        users::list, users::create, users::update,
        children::list, children::create, children::get, children::update, children::status,
        diapers::list, diapers::create, diapers::update, diapers::delete, diapers::restore,
        timeline::timeline, timeline::trash, crate::events::stream,
    ),
    components(schemas(Health, Version, crate::error::ErrorBody, crate::error::ErrorDetail))
)]
pub struct ApiDoc;

struct SessionCookie;
impl Modify for SessionCookie {
    fn modify(&self, api: &mut utoipa::openapi::OpenApi) {
        let c = api.components.get_or_insert_with(Default::default);
        c.add_security_scheme(
            "session",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(
                crate::auth::session::COOKIE,
            ))),
        );
    }
}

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
#[utoipa::path(operation_id = "app_healthz", get, path = "/healthz", responses(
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

/// The running build's version. Public, so the sign-in screen can show it.
#[utoipa::path(operation_id = "app_version", get, path = "/api/v1/version", responses((status = 200, body = Version)))]
pub async fn version() -> Json<Version> {
    Json(VERSION)
}

async fn api_not_found() -> AppError {
    AppError::NotFound
}

pub fn api(state: AppState) -> Router {
    let protected = Router::new()
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/auth/sessions", get(auth::sessions))
        .route("/api/v1/auth/sessions/{id}", delete(auth::delete_session))
        .route(
            "/api/v1/auth/sessions/revoke-others",
            post(auth::revoke_others),
        )
        .route("/api/v1/users", get(users::list).post(users::create))
        .route("/api/v1/users/{id}", patch(users::update))
        .route(
            "/api/v1/children",
            get(children::list).post(children::create),
        )
        .route(
            "/api/v1/children/{id}",
            get(children::get).patch(children::update),
        )
        .route("/api/v1/children/{id}/status", get(children::status))
        .route("/api/v1/children/{id}/timeline", get(timeline::timeline))
        .route("/api/v1/diapers", get(diapers::list).post(diapers::create))
        .route(
            "/api/v1/diapers/{id}",
            patch(diapers::update).delete(diapers::delete),
        )
        .route("/api/v1/diapers/{id}/restore", post(diapers::restore))
        .route("/api/v1/trash", get(timeline::trash))
        .route("/api/v1/events", get(crate::events::stream))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            authn::require_session,
        ));

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/version", get(version))
        .route("/api/v1/auth/login", post(auth::login))
        .merge(protected)
        .route("/api/{*rest}", any(api_not_found))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            authn::check_origin,
        ))
        .with_state(state)
}

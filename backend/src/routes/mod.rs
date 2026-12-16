//! HTTP routes. Handlers stay thin: parse, call `db`/`auth`, return.

pub mod appointments;
pub mod auth;
pub mod baths;
pub mod children;
pub mod diapers;
pub mod documents;
pub mod export;
pub mod feeds;
pub mod growth;
pub mod meds;
pub mod milestones;
pub mod oidc;
pub mod page;
pub mod passkeys;
pub mod pumps;
pub mod record;
pub mod settings;
pub mod sleeps;
pub mod stash;
pub mod stats;
pub mod summary;
pub mod temperatures;
pub mod tests;
pub mod timeline;
pub mod users;

use axum::{
    Json, Router,
    extract::State,
    middleware,
    routing::{any, delete, get, patch, post, put},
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
    ("get", "/api/v1/auth/methods"),
    ("post", "/api/v1/auth/passkeys/login/start"),
    ("post", "/api/v1/auth/passkeys/login/finish"),
    ("get", "/api/v1/auth/oidc/start"),
    ("get", "/api/v1/auth/oidc/callback"),
];

#[derive(OpenApi)]
#[openapi(
    info(title = "Baby Tracker API"),
    modifiers(&SessionCookie),
    paths(
        healthz, version,
        auth::login, auth::logout, auth::me, auth::sessions, auth::delete_session, auth::revoke_others,
        passkeys::methods, passkeys::list, passkeys::register_start, passkeys::register_finish, passkeys::delete,
        passkeys::login_start, passkeys::login_finish,
        oidc::start, oidc::callback, oidc::link, oidc::identities, oidc::unlink,
        users::list, users::create, users::update,
        children::list, children::create, children::get, children::update, children::status,
        diapers::list, diapers::create, diapers::update, diapers::delete, diapers::restore,
        sleeps::list, sleeps::get, sleeps::create, sleeps::start, sleeps::stop, sleeps::update, sleeps::delete, sleeps::restore,
        feeds::list, feeds::get, feeds::create, feeds::start, feeds::switch, feeds::pause, feeds::resume, feeds::stop,
        feeds::update, feeds::delete, feeds::restore,
        pumps::list, pumps::get, pumps::create, pumps::start, pumps::stop, pumps::update, pumps::delete, pumps::restore,
        settings::get, settings::update,
        timeline::timeline, timeline::trash, crate::events::stream,
        meds::list, meds::create, meds::update, meds::list_doses, meds::give, meds::get_dose, meds::update_dose, meds::delete_dose, meds::restore_dose,
        growth::list, growth::create, growth::get, growth::update, growth::delete, growth::restore, growth::percentiles,
        export::export,
        milestones::list, milestones::for_child, milestones::mark, milestones::unmark,
        summary::summary,
        stash::get, stash::adjust, stash::delete, stash::restore,
        documents::list, documents::create, documents::file, documents::get, documents::update, documents::delete, documents::restore,
        appointments::list, appointments::create, appointments::get, appointments::update, appointments::delete, appointments::restore,
        tests::list_types, tests::create_type, tests::update_type,
        tests::list_results, tests::create_result, tests::get_result, tests::update_result, tests::delete_result, tests::restore_result,
        temperatures::list, temperatures::create, temperatures::get, temperatures::update, temperatures::delete, temperatures::restore,
        baths::list, baths::create, baths::get, baths::update, baths::delete, baths::restore,
        stats::sleep_total, stats::sleep_longest, stats::feed_intervals, stats::feed_times, stats::intake, stats::diapers, stats::temperature, stats::pumping,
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
        .route("/api/v1/auth/passkeys", get(passkeys::list))
        .route("/api/v1/auth/oidc/link", post(oidc::link))
        .route("/api/v1/auth/oidc/identities", get(oidc::identities))
        .route("/api/v1/auth/oidc/identities/{id}", delete(oidc::unlink))
        .route("/api/v1/auth/passkeys/{id}", delete(passkeys::delete))
        .route(
            "/api/v1/auth/passkeys/register/start",
            post(passkeys::register_start),
        )
        .route(
            "/api/v1/auth/passkeys/register/finish",
            post(passkeys::register_finish),
        )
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
        .route(
            "/api/v1/children/{id}/stats/sleep-total",
            get(stats::sleep_total),
        )
        .route(
            "/api/v1/children/{id}/stats/sleep-longest",
            get(stats::sleep_longest),
        )
        .route(
            "/api/v1/children/{id}/stats/feed-intervals",
            get(stats::feed_intervals),
        )
        .route(
            "/api/v1/children/{id}/stats/feed-times",
            get(stats::feed_times),
        )
        .route("/api/v1/children/{id}/stats/intake", get(stats::intake))
        .route("/api/v1/children/{id}/stats/diapers", get(stats::diapers))
        .route(
            "/api/v1/children/{id}/stats/temperature",
            get(stats::temperature),
        )
        .route("/api/v1/children/{id}/stats/pumping", get(stats::pumping))
        .route("/api/v1/medications", get(meds::list).post(meds::create))
        .route("/api/v1/medications/{id}", patch(meds::update))
        .route(
            "/api/v1/medication-doses",
            get(meds::list_doses).post(meds::give),
        )
        .route(
            "/api/v1/medication-doses/{id}",
            get(meds::get_dose)
                .patch(meds::update_dose)
                .delete(meds::delete_dose),
        )
        .route(
            "/api/v1/medication-doses/{id}/restore",
            post(meds::restore_dose),
        )
        .route(
            "/api/v1/measurements",
            get(growth::list).post(growth::create),
        )
        .route("/api/v1/measurements/percentiles", get(growth::percentiles))
        .route(
            "/api/v1/measurements/{id}",
            get(growth::get)
                .patch(growth::update)
                .delete(growth::delete),
        )
        .route("/api/v1/measurements/{id}/restore", post(growth::restore))
        .route("/api/v1/children/{id}/export", get(export::export))
        .route("/api/v1/children/{id}/summary", get(summary::summary))
        .route("/api/v1/milk-stash", get(stash::get))
        .route("/api/v1/milk-stash/adjust", post(stash::adjust))
        .route(
            "/api/v1/milk-stash/adjustments/{id}",
            axum::routing::delete(stash::delete),
        )
        .route(
            "/api/v1/milk-stash/adjustments/{id}/restore",
            post(stash::restore),
        )
        .route(
            "/api/v1/children/{id}/documents",
            get(documents::list).post(documents::create).layer(
                axum::extract::DefaultBodyLimit::max(state.config.max_upload_bytes + (1 << 20)),
            ),
        )
        .route(
            "/api/v1/documents/{id}",
            get(documents::get)
                .patch(documents::update)
                .delete(documents::delete),
        )
        .route("/api/v1/documents/{id}/file", get(documents::file))
        .route("/api/v1/documents/{id}/restore", post(documents::restore))
        .route(
            "/api/v1/appointments",
            get(appointments::list).post(appointments::create),
        )
        .route(
            "/api/v1/appointments/{id}",
            get(appointments::get)
                .patch(appointments::update)
                .delete(appointments::delete),
        )
        .route(
            "/api/v1/appointments/{id}/restore",
            post(appointments::restore),
        )
        .route(
            "/api/v1/test-types",
            get(tests::list_types).post(tests::create_type),
        )
        .route("/api/v1/test-types/{id}", patch(tests::update_type))
        .route(
            "/api/v1/children/{id}/test-results",
            get(tests::list_results).post(tests::create_result),
        )
        .route(
            "/api/v1/children/{id}/test-results/{result_id}",
            get(tests::get_result)
                .patch(tests::update_result)
                .delete(tests::delete_result),
        )
        .route(
            "/api/v1/children/{id}/test-results/{result_id}/restore",
            post(tests::restore_result),
        )
        .route(
            "/api/v1/temperatures",
            get(temperatures::list).post(temperatures::create),
        )
        .route(
            "/api/v1/temperatures/{id}",
            get(temperatures::get)
                .patch(temperatures::update)
                .delete(temperatures::delete),
        )
        .route(
            "/api/v1/temperatures/{id}/restore",
            post(temperatures::restore),
        )
        .route("/api/v1/baths", get(baths::list).post(baths::create))
        .route(
            "/api/v1/baths/{id}",
            get(baths::get).patch(baths::update).delete(baths::delete),
        )
        .route("/api/v1/baths/{id}/restore", post(baths::restore))
        .route("/api/v1/sleeps", get(sleeps::list).post(sleeps::create))
        .route("/api/v1/sleeps/start", post(sleeps::start))
        .route(
            "/api/v1/sleeps/{id}",
            get(sleeps::get)
                .patch(sleeps::update)
                .delete(sleeps::delete),
        )
        .route("/api/v1/sleeps/{id}/stop", post(sleeps::stop))
        .route("/api/v1/sleeps/{id}/restore", post(sleeps::restore))
        .route("/api/v1/feeds", get(feeds::list).post(feeds::create))
        .route("/api/v1/feeds/start", post(feeds::start))
        .route(
            "/api/v1/feeds/{id}",
            get(feeds::get).patch(feeds::update).delete(feeds::delete),
        )
        .route("/api/v1/feeds/{id}/switch", post(feeds::switch))
        .route("/api/v1/feeds/{id}/pause", post(feeds::pause))
        .route("/api/v1/feeds/{id}/resume", post(feeds::resume))
        .route("/api/v1/feeds/{id}/stop", post(feeds::stop))
        .route("/api/v1/feeds/{id}/restore", post(feeds::restore))
        .route("/api/v1/pumps", get(pumps::list).post(pumps::create))
        .route("/api/v1/pumps/start", post(pumps::start))
        .route(
            "/api/v1/pumps/{id}",
            get(pumps::get).patch(pumps::update).delete(pumps::delete),
        )
        .route("/api/v1/pumps/{id}/stop", post(pumps::stop))
        .route("/api/v1/pumps/{id}/restore", post(pumps::restore))
        .route(
            "/api/v1/settings",
            get(settings::get).patch(settings::update),
        )
        .route("/api/v1/trash", get(timeline::trash))
        .route("/api/v1/milestones", get(milestones::list))
        .route(
            "/api/v1/children/{id}/milestones",
            get(milestones::for_child),
        )
        .route(
            "/api/v1/children/{id}/milestones/{milestone_id}",
            put(milestones::mark).delete(milestones::unmark),
        )
        .route("/api/v1/events", get(crate::events::stream))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            authn::require_session,
        ));

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/version", get(version))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/methods", get(passkeys::methods))
        .route("/api/v1/auth/oidc/start", get(oidc::start))
        .route("/api/v1/auth/oidc/callback", get(oidc::callback))
        .route(
            "/api/v1/auth/passkeys/login/start",
            post(passkeys::login_start),
        )
        .route(
            "/api/v1/auth/passkeys/login/finish",
            post(passkeys::login_finish),
        )
        .merge(protected)
        .route("/api/{*rest}", any(api_not_found))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            authn::check_origin,
        ))
        .with_state(state)
}

//! Baby Tracker server.

pub mod auth;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod events;
pub mod extract;
pub mod routes;
pub mod security;

use std::{sync::Arc, time::Duration};

use axum::{Router, extract::FromRef};
use serde_json::json;
use sqlx::{Connection, PgConnection, PgPool, postgres::PgPoolOptions};
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::{auth::throttle::IpLimiter, config::Config};

#[derive(Clone, FromRef)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub login_limiter: Arc<IpLimiter>,
    /// Change events from Postgres, fanned out to SSE clients.
    pub events: events::Bus,
    /// `None` when `APP_ORIGIN` can't be a passkey relying party.
    pub passkeys: Option<Arc<auth::passkeys::Passkeys>>,
    /// `None` unless `OIDC_ISSUER_URL` is set.
    pub oidc: Option<Arc<auth::oidc::Oidc>>,
}

impl AppState {
    pub fn new(pool: PgPool, config: Config) -> Self {
        let passkeys = auth::passkeys::Passkeys::new(&config.app_origin).map(Arc::new);
        let oidc = config
            .oidc
            .clone()
            .map(|c| Arc::new(auth::oidc::Oidc::new(c)));
        Self {
            pool,
            config: Arc::new(config),
            // Per IP: 20 login attempts per 5 minutes, on top of the per-account delay.
            login_limiter: Arc::new(IpLimiter::new(20, Duration::from_secs(300))),
            events: events::bus(),
            passkeys,
            oidc,
        }
    }
}

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../migrations");

/// Small error type for startup, so `main` can report any failure.
pub mod anyhow_like {
    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
}

/// Connect, retrying until Postgres is ready (it may still be starting).
pub async fn connect_with_retry(url: &str, attempts: u32) -> Result<PgConnection, sqlx::Error> {
    let mut last = None;
    for i in 0..attempts {
        match PgConnection::connect(url).await {
            Ok(c) => return Ok(c),
            Err(e) => {
                tracing::warn!(attempt = i + 1, error = %e, "database not ready");
                last = Some(e);
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
    Err(last.expect("attempts > 0"))
}

/// Run migrations as the schema owner, on a connection that is closed after.
pub async fn migrate(owner_url: &str) -> anyhow_like::Result<()> {
    let mut conn = connect_with_retry(owner_url, 30).await?;
    MIGRATOR.run(&mut conn).await?;
    conn.close().await?;
    Ok(())
}

pub async fn app_pool(url: &str) -> Result<PgPool, sqlx::Error> {
    // JIT costs more than it saves on our small queries: the pumping stats
    // took ~10x longer with it on.
    let opts = url
        .parse::<sqlx::postgres::PgConnectOptions>()?
        .options([("jit", "off")]);
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(opts)
        .await
}

/// Startup step 4: the first admin, only when there are no users at all.
/// Seed or update the test types from `data/tests.json` (embedded).
/// Also seeds the milestone list from `data/milestones.json`.
pub async fn seed(pool: &PgPool) -> anyhow_like::Result<db::test_types::SeedReport> {
    let report = db::test_types::seed(pool, include_str!("../../data/tests.json"))
        .await
        .map_err(|e| e.to_string())?;
    let changed = db::milestones::seed(pool, include_str!("../../data/milestones.json"))
        .await
        .map_err(|e| e.to_string())?;
    tracing::info!(changed, "milestones seeded");
    Ok(report)
}

/// Purge appointments deleted long ago that nothing live points at any more.
async fn purge_appointments(pool: &PgPool, days: i64) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "DELETE FROM appointments a WHERE a.deleted_at < now() - make_interval(days => $1::int)
         AND NOT EXISTS (SELECT 1 FROM measurements m WHERE m.appointment_id = a.id)
         AND NOT EXISTS (SELECT 1 FROM test_results r WHERE r.appointment_id = a.id)",
    )
    .bind(days)
    .execute(pool)
    .await?
    .rows_affected())
}

pub async fn ensure_admin(
    pool: &PgPool,
    admin: Option<&(String, String)>,
) -> anyhow_like::Result<bool> {
    let Some((username, password)) = admin else {
        return Ok(false);
    };
    if db::users::count(pool).await? > 0 {
        return Ok(false);
    }
    let hash = auth::password::hash(password.clone()).await?;
    let mut tx = pool.begin().await?;
    let user = db::users::create(
        &mut *tx,
        db::users::NewUser {
            username,
            display_name: username,
            email: None,
            password_hash: &hash,
            is_admin: true,
        },
    )
    .await?;
    db::audit::log(
        &mut *tx,
        None,
        None,
        "user_created",
        json!({ "user_id": user.id, "is_admin": true, "by": "ADMIN_USERNAME" }),
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Hourly: drop expired sessions and stale login counters, and purge records
/// deleted more than 30 days ago.
pub fn spawn_cleanup(pool: PgPool, upload_dir: std::path::PathBuf) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            let s = db::sessions::purge_expired(&pool).await;
            let t = db::throttle::purge_old(&pool).await;
            let days = domain::retention::TRASH_DAYS;
            let records = async {
                use db::generic::purge;
                // Documents first: they point at visits and results. Their files go with them.
                let files: Vec<String> = db::documents::purge(&pool, days)
                    .await?
                    .into_iter()
                    .flatten()
                    .collect();
                let docs = files.len() as u64;
                routes::documents::remove_files(&upload_dir, files).await;
                Ok::<_, sqlx::Error>(
                    docs + db::diapers::purge(&pool, days).await?
                        + purge::<db::feeds::Feed>(&pool, days).await?
                        + purge::<db::sleeps::Sleep>(&pool, days).await?
                        + purge::<db::pumps::Pump>(&pool, days).await?
                        + purge::<db::medications::Dose>(&pool, days).await?
                        + purge::<db::temperatures::Temperature>(&pool, days).await?
                        + purge::<db::baths::Bath>(&pool, days).await?
                        + purge::<db::measurements::Measurement>(&pool, days).await?
                        + purge::<db::test_results::TestResult>(&pool, days).await?
                        + purge::<db::stash::Adjustment>(&pool, days).await?
                        // Appointments last: purged results and measurements no longer point at them.
                        + purge_appointments(&pool, days).await?,
                )
            }
            .await;
            match (s, t, records) {
                (Ok(s), Ok(t), Ok(r)) => {
                    tracing::info!(sessions = s, throttle = t, records = r, "cleanup")
                }
                (s, t, r) => tracing::warn!(?s, ?t, ?r, "cleanup failed"),
            }
        }
    });
}

/// The full router: API routes, then the React build for everything else
/// (unknown paths get `index.html`, so client-side routes work).
pub fn app(state: AppState) -> Router {
    let dir = state.config.static_dir.clone();
    let spa = ServeDir::new(&dir).fallback(ServeFile::new(dir.join("index.html")));
    let mut router = routes::api(state)
        .layer(axum::middleware::map_response(extract::json_rejections))
        .fallback_service(spa);
    for layer in security::layers() {
        router = router.layer(layer);
    }
    router.layer(TraceLayer::new_for_http())
}

//! Baby Tracker server.

pub mod config;
pub mod error;
pub mod routes;
pub mod security;

use std::{path::Path, time::Duration};

use axum::Router;
use sqlx::{Connection, PgConnection, PgPool, postgres::PgPoolOptions};
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
}

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../migrations");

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
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(url)
        .await
}

/// The full router: API routes, then the React build for everything else
/// (unknown paths get `index.html`, so client-side routes work).
pub fn app(state: AppState, static_dir: &Path) -> Router {
    let spa = ServeDir::new(static_dir).fallback(ServeFile::new(static_dir.join("index.html")));
    let mut router = routes::api().with_state(state).fallback_service(spa);
    for layer in security::layers() {
        router = router.layer(layer);
    }
    router.layer(TraceLayer::new_for_http())
}

/// Small error type for startup, so `main` can report any failure.
pub mod anyhow_like {
    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
}

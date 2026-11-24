use std::process::ExitCode;

use baby_tracker::{AppState, anyhow_like::Result, app, app_pool, config::Config, migrate, routes};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use utoipa::OpenApi;

#[tokio::main]
async fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None | Some("serve") => run(serve().await),
        Some("healthcheck") => run(healthcheck().await),
        Some("openapi") => {
            println!(
                "{}",
                routes::ApiDoc::openapi()
                    .to_pretty_json()
                    .expect("serializable")
            );
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command {other:?}; use serve, healthcheck or openapi");
            ExitCode::from(2)
        }
    }
}

fn run(r: Result<()>) -> ExitCode {
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<()> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let config = Config::from_env()?;
    tracing::info!(
        version = routes::VERSION.version,
        commit = routes::VERSION.commit,
        "starting"
    );

    migrate(&config.migration_database_url).await?;
    tracing::info!("migrations applied");

    let pool = app_pool(&config.database_url).await?;
    let router = app(AppState { pool }, &config.static_dir);
    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %config.bind, origin = %config.app_origin, "listening");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = term.recv() => {},
    }
}

/// For the container health check: the runtime image has no curl.
async fn healthcheck() -> Result<()> {
    let port = std::env::var("BIND")
        .ok()
        .and_then(|b| b.rsplit(':').next().map(str::to_owned))
        .unwrap_or_else(|| "8080".into());
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port.parse::<u16>()?)).await?;
    s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .await?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await?;
    let status = String::from_utf8_lossy(&buf);
    if status.starts_with("HTTP/1.1 200") || status.starts_with("HTTP/1.0 200") {
        Ok(())
    } else {
        Err(format!("unhealthy: {}", status.lines().next().unwrap_or("")).into())
    }
}

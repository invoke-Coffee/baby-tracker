//! Integration tests against a real Postgres.
//!
//! `TEST_DATABASE_URL` is a superuser URL (like the db container's POSTGRES_USER).
//! Each run makes a fresh database, so tests don't share state. Without the
//! variable the tests are skipped locally, but fail in CI (`CI` set).

use std::time::{SystemTime, UNIX_EPOCH};

use axum::{body::Body, http::Request};
use baby_tracker::{AppState, app, app_pool, migrate};
use http_body_util::BodyExt;
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;

const APP_PW: &str = "baby_app_test";

fn admin_url() -> Option<String> {
    match std::env::var("TEST_DATABASE_URL") {
        Ok(u) => Some(u),
        Err(_) if std::env::var_os("CI").is_some() => panic!("TEST_DATABASE_URL must be set in CI"),
        Err(_) => {
            eprintln!("skipping: TEST_DATABASE_URL not set");
            None
        }
    }
}

fn with_db(url: &str, db: &str) -> String {
    let (base, _) = url.rsplit_once('/').expect("URL has a database");
    format!("{base}/{db}")
}

fn with_user(url: &str, user: &str, pw: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap();
    let host = rest.rsplit_once('@').map(|(_, h)| h).unwrap_or(rest);
    format!("{scheme}://{user}:{pw}@{host}")
}

/// A fresh database with the same roles the initdb script creates.
async fn fresh_db(admin: &str) -> (String, String) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let db = format!("t_{}_{}", std::process::id(), nanos);
    let mut c = PgConnection::connect(admin).await.expect("connect admin");
    // Separate statements: CREATE DATABASE can't run in a multi-statement batch.
    // Both tests may create the role at once; losing that race is fine.
    if let Err(e) = sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE ROLE baby_app LOGIN PASSWORD '{APP_PW}'"
    )))
    .execute(&mut c)
    .await
    {
        let msg = e.to_string();
        assert!(
            msg.contains("already exists") || msg.contains("duplicate key"),
            "create role: {msg}"
        );
    }
    // Test-only: db is generated here, not user input.
    for stmt in [
        format!("CREATE DATABASE {db}"),
        format!("GRANT CONNECT ON DATABASE {db} TO baby_app"),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(stmt))
            .execute(&mut c)
            .await
            .expect("create db");
    }
    let owner = with_db(admin, &db);
    let app_url = with_user(&owner, "baby_app", APP_PW);
    (owner, app_url)
}

#[tokio::test]
async fn app_role_cannot_change_schema_but_owner_can() {
    let Some(admin) = admin_url() else { return };
    let (owner, app_url) = fresh_db(&admin).await;
    migrate(&owner).await.expect("migrations");

    let mut app = PgConnection::connect(&app_url)
        .await
        .expect("connect as app");
    let err = sqlx::query("CREATE TABLE nope (id int)")
        .execute(&mut app)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("permission denied"),
        "unexpected: {err}"
    );

    let mut own = PgConnection::connect(&owner).await.unwrap();
    sqlx::query("CREATE TABLE things (id int)")
        .execute(&mut own)
        .await
        .expect("owner creates");

    // Default privileges from 0001_grants: the app gets rows, not DDL.
    sqlx::query("INSERT INTO things VALUES (1)")
        .execute(&mut app)
        .await
        .expect("app inserts");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM things")
        .fetch_one(&mut app)
        .await
        .unwrap();
    assert_eq!(n, 1);
    let err = sqlx::query("DROP TABLE things")
        .execute(&mut app)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("must be owner"),
        "unexpected: {err}"
    );
}

#[tokio::test]
async fn http_surface() {
    let Some(admin) = admin_url() else { return };
    let (owner, app_url) = fresh_db(&admin).await;
    migrate(&owner).await.unwrap();
    let pool = app_pool(&app_url).await.unwrap();

    let web = std::env::temp_dir().join(format!("bt-web-{}", std::process::id()));
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<!doctype html><title>stub</title>").unwrap();
    let router = app(AppState { pool }, &web);

    let get = |path: &str| Request::get(path).body(Body::empty()).unwrap();

    let r = router.clone().oneshot(get("/healthz")).await.unwrap();
    assert_eq!(r.status(), 200);
    let h = r.headers();
    assert!(
        h["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["referrer-policy"], "no-referrer");

    let r = router
        .clone()
        .oneshot(get("/api/v1/version"))
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let body: serde_json::Value =
        serde_json::from_slice(&r.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));

    let r = router.clone().oneshot(get("/api/v1/nope")).await.unwrap();
    assert_eq!(r.status(), 404);
    let body: serde_json::Value =
        serde_json::from_slice(&r.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["error"], "not_found");

    // Client-side routes fall back to index.html.
    let r = router
        .clone()
        .oneshot(get("/some/client/route"))
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let html = r.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&html).contains("stub"));
}

//! Shared test helpers: a fresh migrated database per test, the router, and a
//! small request builder.
#![allow(dead_code)]

use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Router,
    body::Body,
    http::{Request, Response, header},
};
use baby_tracker::{AppState, app, app_pool, config::Config, ensure_admin, migrate};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection, PgPool};
use tower::ServiceExt;

pub const APP_PW: &str = "baby_app_test";
pub const ORIGIN: &str = "https://baby.test";
pub const ADMIN_PW: &str = "correct horse battery";

pub fn admin_url() -> Option<String> {
    match std::env::var("TEST_DATABASE_URL") {
        Ok(u) => Some(u),
        Err(_) if std::env::var_os("CI").is_some() => panic!("TEST_DATABASE_URL must be set in CI"),
        Err(_) => {
            eprintln!("skipping: TEST_DATABASE_URL not set");
            None
        }
    }
}

pub fn with_db(url: &str, db: &str) -> String {
    let (base, _) = url.rsplit_once('/').expect("URL has a database");
    format!("{base}/{db}")
}

pub fn with_user(url: &str, user: &str, pw: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap();
    let host = rest.rsplit_once('@').map(|(_, h)| h).unwrap_or(rest);
    format!("{scheme}://{user}:{pw}@{host}")
}

/// A fresh database with the same roles the initdb script creates.
pub async fn fresh_db(admin: &str) -> (String, String) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let db = format!("t_{}_{}", std::process::id(), nanos);
    let mut c = PgConnection::connect(admin).await.expect("connect admin");
    // Tests run in parallel and may race to create the role; losing is fine.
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
    // Test-only: db is generated here, not user input. Separate statements:
    // CREATE DATABASE can't run in a multi-statement batch.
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

pub struct T {
    pub router: Router,
    pub pool: PgPool,
    pub owner: String,
    pub state: AppState,
}

/// Migrated database, an admin `admin`, and the router.
pub async fn setup() -> Option<T> {
    let admin = admin_url()?;
    let (owner, app_url) = fresh_db(&admin).await;
    migrate(&owner).await.expect("migrations");
    let pool = app_pool(&app_url).await.unwrap();
    baby_tracker::seed(&pool).await.unwrap();
    ensure_admin(&pool, Some(&("admin".into(), ADMIN_PW.into())))
        .await
        .unwrap();
    let web = std::env::temp_dir().join(format!("bt-web-{}", std::process::id()));
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<!doctype html><title>stub</title>").unwrap();
    let mut config = Config::for_tests(ORIGIN);
    config.static_dir = web;
    let state = AppState::new(pool.clone(), config);
    Some(T {
        router: app(state.clone()),
        pool,
        owner,
        state,
    })
}

pub struct Req {
    method: &'static str,
    path: String,
    body: Option<Value>,
    cookie: Option<String>,
    origin: Option<&'static str>,
    ip: Option<&'static str>,
}

pub fn req(method: &'static str, path: impl Into<String>) -> Req {
    Req {
        method,
        path: path.into(),
        body: None,
        cookie: None,
        origin: Some(ORIGIN),
        ip: None,
    }
}

impl Req {
    pub fn json(mut self, v: Value) -> Self {
        self.body = Some(v);
        self
    }
    pub fn cookie(mut self, c: &str) -> Self {
        self.cookie = Some(c.into());
        self
    }
    pub fn origin(mut self, o: Option<&'static str>) -> Self {
        self.origin = o;
        self
    }
    pub fn ip(mut self, ip: &'static str) -> Self {
        self.ip = Some(ip);
        self
    }
    pub async fn send(self, t: &T) -> (u16, Value, Response<Body>) {
        let mut b = Request::builder().method(self.method).uri(&self.path);
        if let Some(o) = self.origin {
            b = b.header(header::ORIGIN, o);
        }
        if let Some(c) = &self.cookie {
            b = b.header(header::COOKIE, c);
        }
        if let Some(ip) = self.ip {
            b = b.header("x-forwarded-for", ip);
        }
        let body = match self.body {
            Some(v) => {
                b = b.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let resp = t
            .router
            .clone()
            .oneshot(b.body(body).unwrap())
            .await
            .unwrap();
        let status = resp.status().as_u16();
        let (parts, body) = resp.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json, Response::from_parts(parts, Body::empty()))
    }
}

pub fn session_cookie(resp: &Response<Body>) -> String {
    let set = resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("Set-Cookie")
        .to_str()
        .unwrap();
    set.split(';').next().unwrap().to_owned()
}

pub async fn login(t: &T, user: &str, pw: &str) -> String {
    let (s, body, resp) = req("POST", "/api/v1/auth/login")
        .json(json!({"username": user, "password": pw}))
        .send(t)
        .await;
    assert_eq!(s, 200, "login {user}: {body}");
    session_cookie(&resp)
}

pub async fn age_throttle(t: &T, name: &str) {
    let mut own = PgConnection::connect(&t.owner).await.unwrap();
    sqlx::query("UPDATE login_throttle SET last_failure_at = now() - interval '10 minutes' WHERE username = $1")
        .bind(name)
        .execute(&mut own)
        .await
        .unwrap();
}

/// An admin session and a child to log against.
pub async fn with_child(t: &T) -> (String, String) {
    let admin = login(t, "admin", ADMIN_PW).await;
    let (s, child, _) = req("POST", "/api/v1/children")
        .json(json!({"name": "Robin", "born_at": "2026-11-01T04:30:00Z", "gestational_age_days": 275, "sex": "female"}))
        .cookie(&admin)
        .send(t)
        .await;
    assert_eq!(s, 201, "{child}");
    (admin, child["id"].as_str().unwrap().to_owned())
}

/// Run SQL as the schema owner (for test setup the app role can't do).
pub async fn as_owner(t: &T, sql: &'static str, id: &str) {
    let mut own = PgConnection::connect(&t.owner).await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(uuid::Uuid::parse_str(id).unwrap())
        .execute(&mut own)
        .await
        .unwrap();
}

/// Pretend the last failed login for `name` was just now, so a retry is
/// throttled however slowly the previous request ran under load.
pub async fn fresh_throttle(t: &T, name: &str) {
    let mut own = PgConnection::connect(&t.owner).await.unwrap();
    sqlx::query("UPDATE login_throttle SET last_failure_at = now() WHERE username = $1")
        .bind(name)
        .execute(&mut own)
        .await
        .unwrap();
}

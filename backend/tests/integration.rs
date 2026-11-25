//! Integration tests against a real Postgres.
//!
//! `TEST_DATABASE_URL` is a superuser URL (like the db container's POSTGRES_USER).
//! Each test makes a fresh database. Without the variable the tests are skipped
//! locally, but fail in CI (`CI` set).

mod common;

use axum::http::header;
use baby_tracker::routes;
use common::*;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use utoipa::OpenApi;

#[tokio::test]
async fn app_role_cannot_change_schema_or_audit() {
    let Some(t) = setup().await else { return };
    let mut app = t.pool.acquire().await.unwrap();
    let err = sqlx::query("CREATE TABLE nope (id int)")
        .execute(&mut *app)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("permission denied"),
        "unexpected: {err}"
    );

    let mut own = PgConnection::connect(&t.owner).await.unwrap();
    sqlx::query("CREATE TABLE things (id int)")
        .execute(&mut own)
        .await
        .expect("owner creates");
    sqlx::query("INSERT INTO things VALUES (1)")
        .execute(&mut *app)
        .await
        .expect("app inserts");
    let err = sqlx::query("DROP TABLE things")
        .execute(&mut *app)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("must be owner"),
        "unexpected: {err}"
    );

    // audit_log is append-only for the app (ensure_admin wrote one row).
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log")
        .fetch_one(&mut *app)
        .await
        .unwrap();
    assert!(n >= 1);
    for sql in [
        "UPDATE audit_log SET action = 'x'",
        "DELETE FROM audit_log",
        "DELETE FROM record_history",
    ] {
        let err = sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&mut *app)
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("permission denied"),
            "{sql}: {err}"
        );
    }
}

#[tokio::test]
async fn http_surface_and_security_headers() {
    let Some(t) = setup().await else { return };
    let (s, _, resp) = req("GET", "/healthz").send(&t).await;
    assert_eq!(s, 200);
    let h = resp.headers();
    let csp = h["content-security-policy"].to_str().unwrap();
    for part in [
        "default-src 'self'",
        "script-src 'self'",
        "frame-ancestors 'none'",
        "require-trusted-types-for 'script'",
    ] {
        assert!(csp.contains(part), "CSP lacks {part}");
    }
    assert!(!csp.contains("unsafe-eval"));
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["referrer-policy"], "no-referrer");
    assert_eq!(
        h["permissions-policy"],
        "camera=(self), microphone=(), geolocation=()"
    );

    let (s, body, _) = req("GET", "/api/v1/version").send(&t).await;
    assert_eq!(s, 200);
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));

    let (s, body, _) = req("GET", "/api/v1/nope").send(&t).await;
    assert_eq!(s, 404);
    assert_eq!(body["error"]["code"], "not_found");

    let (s, _, _) = req("GET", "/some/client/route").send(&t).await;
    assert_eq!(s, 200, "SPA fallback");
}

/// Walks the OpenAPI spec, so new endpoints are covered automatically.
#[tokio::test]
async fn every_non_public_endpoint_needs_a_session() {
    let Some(t) = setup().await else { return };
    let spec = serde_json::to_value(routes::ApiDoc::openapi()).unwrap();
    let mut checked = 0;
    for (path, ops) in spec["paths"].as_object().unwrap() {
        for method in ops.as_object().unwrap().keys() {
            let public = routes::PUBLIC.contains(&(method.as_str(), path.as_str()));
            let concrete = path.replace("{id}", "00000000-0000-0000-0000-000000000000");
            let m: &'static str = Box::leak(method.to_uppercase().into_boxed_str());
            let (s, body, _) = req(m, concrete).json(json!({})).send(&t).await;
            if public {
                assert_ne!(s, 401, "{method} {path} is public but answered 401");
            } else {
                assert_eq!(s, 401, "{method} {path} without a session: {s} {body}");
                assert_eq!(body["error"]["code"], "unauthorized");
                checked += 1;
            }
        }
    }
    assert!(checked >= 8, "only {checked} protected operations found");
}

#[tokio::test]
async fn login_cookie_me_logout() {
    let Some(t) = setup().await else { return };
    let (s, body, resp) = req("POST", "/api/v1/auth/login")
        .json(json!({"username": "Admin", "password": ADMIN_PW}))
        .send(&t)
        .await;
    assert_eq!(s, 200, "{body}");
    assert_eq!(body["username"], "admin");
    let set = resp.headers()[header::SET_COOKIE].to_str().unwrap();
    for flag in [
        "__Host-session=",
        "HttpOnly",
        "Secure",
        "SameSite=Lax",
        "Path=/",
        "Max-Age=2592000",
    ] {
        assert!(set.contains(flag), "cookie lacks {flag}: {set}");
    }
    assert!(
        !set.contains("Domain="),
        "__Host- cookies must not set Domain"
    );
    let cookie = session_cookie(&resp);
    assert!(
        cookie.len() > "__Host-session=".len() + 40,
        "token too short"
    );

    // The database stores only the token's hash.
    let token = cookie.split_once('=').unwrap().1;
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE id = $1")
        .bind(token)
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(stored, 0, "raw token found in sessions");

    let (s, body, _) = req("GET", "/api/v1/auth/me").cookie(&cookie).send(&t).await;
    assert_eq!((s, body["is_admin"].clone()), (200, json!(true)));

    let (s, _, _) = req("GET", "/api/v1/auth/sessions")
        .cookie(&cookie)
        .send(&t)
        .await;
    assert_eq!(s, 200);

    let (s, _, resp) = req("POST", "/api/v1/auth/logout")
        .cookie(&cookie)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    assert!(
        resp.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    let (s, _, _) = req("GET", "/api/v1/auth/me").cookie(&cookie).send(&t).await;
    assert_eq!(s, 401);

    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log ORDER BY id")
        .fetch_all(&t.pool)
        .await
        .unwrap();
    assert!(actions.contains(&"login".to_owned()));
}

#[tokio::test]
async fn foreign_or_missing_origin_is_rejected() {
    let Some(t) = setup().await else { return };
    let body = json!({"username": "admin", "password": ADMIN_PW});
    for origin in [
        Some("https://evil.example"),
        Some("https://baby.test.evil.example"),
        None,
    ] {
        let (s, b, _) = req("POST", "/api/v1/auth/login")
            .json(body.clone())
            .origin(origin)
            .send(&t)
            .await;
        assert_eq!(
            (s, b["error"]["code"].clone()),
            (403, json!("origin_mismatch")),
            "origin {origin:?}"
        );
    }
    // Reads don't need it.
    let (s, _, _) = req("GET", "/api/v1/version").origin(None).send(&t).await;
    assert_eq!(s, 200);
}

#[tokio::test]
async fn login_delay_grows_and_resets() {
    let Some(t) = setup().await else { return };
    let bad = json!({"username": "admin", "password": "wrong password"});
    let good = json!({"username": "admin", "password": ADMIN_PW});

    let (s, b, _) = req("POST", "/api/v1/auth/login")
        .json(bad.clone())
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["code"].clone()),
        (401, json!("invalid_credentials"))
    );
    // Right away: wait 1 s, even with the right password. The server counts
    // from the failure, so a step slowed past a second by a busy test machine
    // (parallel argon2) may see less of the wait left; only a fast step is exact.
    let t0 = std::time::Instant::now();
    fresh_throttle(&t, "admin").await;
    let (s, b, resp) = req("POST", "/api/v1/auth/login")
        .json(good.clone())
        .send(&t)
        .await;
    if t0.elapsed() < std::time::Duration::from_millis(900) {
        assert_eq!(
            (s, b["error"]["code"].clone()),
            (429, json!("login_throttled"))
        );
        assert_eq!(b["error"]["details"]["retry_after_seconds"], 1);
        assert_eq!(resp.headers()[header::RETRY_AFTER], "1");
    }

    age_throttle(&t, "admin").await;
    let (s, _, _) = req("POST", "/api/v1/auth/login")
        .json(bad.clone())
        .send(&t)
        .await;
    assert_eq!(s, 401);
    let t0 = std::time::Instant::now();
    fresh_throttle(&t, "admin").await;
    let (s, b, _) = req("POST", "/api/v1/auth/login")
        .json(bad.clone())
        .send(&t)
        .await;
    let wait = b["error"]["details"]["retry_after_seconds"].as_u64();
    if t0.elapsed() < std::time::Duration::from_millis(900) {
        assert_eq!((s, wait), (429, Some(2)), "delay grows");
    } else {
        assert!(
            s == 401 || matches!(wait, Some(1..=2)),
            "delay grows: {s} {b}"
        );
    }

    age_throttle(&t, "admin").await;
    let (s, _, _) = req("POST", "/api/v1/auth/login")
        .json(good.clone())
        .send(&t)
        .await;
    assert_eq!(s, 200);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM login_throttle")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "success resets the counter");

    // Unknown names behave the same, so the delay doesn't reveal accounts.
    let ghost = json!({"username": "nobody", "password": "whatever1"});
    let (s, _, _) = req("POST", "/api/v1/auth/login")
        .json(ghost.clone())
        .send(&t)
        .await;
    assert_eq!(s, 401);
    fresh_throttle(&t, "nobody").await;
    let (s, _, _) = req("POST", "/api/v1/auth/login").json(ghost).send(&t).await;
    assert_eq!(s, 429);
}

#[tokio::test]
async fn per_ip_login_limit() {
    let Some(t) = setup().await else { return };
    for i in 0..20 {
        let body = json!({"username": format!("user{i}"), "password": "wrong password"});
        let (s, _, _) = req("POST", "/api/v1/auth/login")
            .json(body)
            .ip("203.0.113.9")
            .send(&t)
            .await;
        assert_eq!(s, 401, "attempt {i}");
    }
    let body = json!({"username": "admin", "password": ADMIN_PW});
    let (s, b, _) = req("POST", "/api/v1/auth/login")
        .json(body.clone())
        .ip("203.0.113.9")
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["code"].clone()),
        (429, json!("too_many_requests"))
    );
    // Another client is unaffected.
    let (s, _, _) = req("POST", "/api/v1/auth/login")
        .json(body)
        .ip("203.0.113.10")
        .send(&t)
        .await;
    assert_eq!(s, 200);
}

#[tokio::test]
async fn password_change_ends_other_sessions() {
    let Some(t) = setup().await else { return };
    let a = login(&t, "admin", ADMIN_PW).await;
    let b = login(&t, "admin", ADMIN_PW).await;
    let id = req("GET", "/api/v1/auth/me").cookie(&a).send(&t).await.1["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let (s, body, _) = req("PATCH", format!("/api/v1/users/{id}"))
        .json(json!({"password": "a brand new password"}))
        .cookie(&a)
        .send(&t)
        .await;
    assert_eq!(s, 422, "needs current_password: {body}");
    let (s, _, _) = req("PATCH", format!("/api/v1/users/{id}"))
        .json(json!({"password": "a brand new password", "current_password": "nope nope"}))
        .cookie(&a)
        .send(&t)
        .await;
    assert_eq!(s, 422);
    let (s, body, _) = req("PATCH", format!("/api/v1/users/{id}"))
        .json(json!({"password": "a brand new password", "current_password": ADMIN_PW}))
        .cookie(&a)
        .send(&t)
        .await;
    assert_eq!(s, 200, "{body}");

    assert_eq!(
        req("GET", "/api/v1/auth/me").cookie(&b).send(&t).await.0,
        401,
        "other session ended"
    );
    assert_eq!(
        req("GET", "/api/v1/auth/me").cookie(&a).send(&t).await.0,
        200,
        "this session kept"
    );
    login(&t, "admin", "a brand new password").await;
}

#[tokio::test]
async fn users_admin_rules() {
    let Some(t) = setup().await else { return };
    let admin = login(&t, "admin", ADMIN_PW).await;
    let new = json!({"username": "jamie", "display_name": "Jamie", "password": "jamie's password", "is_admin": false});

    let (s, body, _) = req("POST", "/api/v1/users")
        .json(json!({"username": "Bad Name!", "display_name": "", "password": "short"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 422);
    for f in ["username", "display_name", "password"] {
        assert!(
            body["error"]["details"]["fields"].get(f).is_some(),
            "{f} not flagged: {body}"
        );
    }

    let (s, jamie, _) = req("POST", "/api/v1/users")
        .json(new.clone())
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 201, "{jamie}");
    let (s, b, _) = req("POST", "/api/v1/users")
        .json(new.clone())
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["code"].clone()),
        (409, json!("username_taken"))
    );

    let j = login(&t, "jamie", "jamie's password").await;
    let other = json!({"username": "sam", "display_name": "Sam", "password": "sam's password"});
    assert_eq!(
        req("POST", "/api/v1/users")
            .json(other)
            .cookie(&j)
            .send(&t)
            .await
            .0,
        403,
        "non-admin can't add users"
    );
    let jid = jamie["id"].as_str().unwrap();
    assert_eq!(
        req("PATCH", format!("/api/v1/users/{jid}"))
            .json(json!({"is_admin": true}))
            .cookie(&j)
            .send(&t)
            .await
            .0,
        403
    );
    let (s, b, _) = req("PATCH", format!("/api/v1/users/{jid}"))
        .json(json!({"display_name": "Jamie R", "email": "j@example.com"}))
        .cookie(&j)
        .send(&t)
        .await;
    assert_eq!(
        (s, b["display_name"].clone(), b["email"].clone()),
        (200, json!("Jamie R"), json!("j@example.com"))
    );
    let (_, b, _) = req("PATCH", format!("/api/v1/users/{jid}"))
        .json(json!({"email": null}))
        .cookie(&j)
        .send(&t)
        .await;
    assert_eq!(b["email"], Value::Null, "null clears email");

    // The last admin can't be demoted.
    let aid = req("GET", "/api/v1/auth/me")
        .cookie(&admin)
        .send(&t)
        .await
        .1["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, b, _) = req("PATCH", format!("/api/v1/users/{aid}"))
        .json(json!({"is_admin": false}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!((s, b["error"]["code"].clone()), (409, json!("last_admin")));

    // Admin ends Jamie's sessions by changing their password.
    let (s, _, _) = req("PATCH", format!("/api/v1/users/{jid}"))
        .json(json!({"password": "reset by admin"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 200);
    assert_eq!(
        req("GET", "/api/v1/auth/me").cookie(&j).send(&t).await.0,
        401
    );

    let (s, list, _) = req("GET", "/api/v1/users").cookie(&admin).send(&t).await;
    assert_eq!((s, list.as_array().unwrap().len()), (200, 2));
    assert!(
        list.to_string().find("password").is_none(),
        "no hashes in the API"
    );
}

#[tokio::test]
async fn sessions_list_and_revoke() {
    let Some(t) = setup().await else { return };
    let a = login(&t, "admin", ADMIN_PW).await;
    let b = login(&t, "admin", ADMIN_PW).await;
    let c = login(&t, "admin", ADMIN_PW).await;
    let (_, list, _) = req("GET", "/api/v1/auth/sessions")
        .cookie(&a)
        .send(&t)
        .await;
    let list = list.as_array().unwrap().clone();
    assert_eq!(list.len(), 3);
    assert_eq!(list.iter().filter(|s| s["current"] == true).count(), 1);

    let b_id = list.iter().find(|s| s["current"] == false).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, _, _) = req("DELETE", format!("/api/v1/auth/sessions/{b_id}"))
        .cookie(&a)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    let alive: Vec<u16> = futures_status(&t, &[&b, &c]).await;
    assert_eq!(
        alive.iter().filter(|s| **s == 401).count(),
        1,
        "exactly one of b/c was revoked"
    );

    let (s, body, _) = req("POST", "/api/v1/auth/sessions/revoke-others")
        .cookie(&a)
        .send(&t)
        .await;
    assert_eq!((s, body["revoked"].clone()), (200, json!(1)));
    assert_eq!(futures_status(&t, &[&b, &c]).await, vec![401, 401]);
    assert_eq!(
        req("GET", "/api/v1/auth/me").cookie(&a).send(&t).await.0,
        200
    );
}

async fn futures_status(t: &T, cookies: &[&str]) -> Vec<u16> {
    let mut out = vec![];
    for c in cookies {
        out.push(req("GET", "/api/v1/auth/me").cookie(c).send(t).await.0);
    }
    out
}

//! Admins managing other people: disabling and enabling accounts, and
//! editing a child without leaving records before the birth.

mod common;

use common::*;
use serde_json::{Value, json};

async fn call(
    t: &T,
    c: &str,
    m: &'static str,
    path: impl Into<String>,
    body: Option<Value>,
) -> (u16, Value) {
    let mut r = req(m, path).cookie(c);
    if let Some(b) = body {
        r = r.json(b);
    }
    let (s, v, _) = r.send(t).await;
    (s, v)
}

const CAROL_PW: &str = "carol long password";

async fn carol(t: &T, admin: &str, is_admin: bool) -> String {
    let (s, v) = call(
        t,
        admin,
        "POST",
        "/api/v1/users",
        Some(json!({"username": "carol", "display_name": "Carol", "password": CAROL_PW, "is_admin": is_admin})),
    )
    .await;
    assert_eq!(s, 201, "{v}");
    v["id"].as_str().unwrap().to_owned()
}

async fn my_id(t: &T, c: &str) -> String {
    let (_, me) = call(t, c, "GET", "/api/v1/auth/me", None).await;
    me["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_disabled_person_is_signed_out_and_cant_sign_in_until_enabled() {
    let Some(t) = setup().await else { return };
    let admin = login(&t, "admin", ADMIN_PW).await;
    let id = carol(&t, &admin, false).await;
    let theirs = login(&t, "carol", CAROL_PW).await;

    // Only an admin can disable, and nobody can disable themselves.
    let (s, _) = call(
        &t,
        &theirs,
        "PATCH",
        format!("/api/v1/users/{id}"),
        Some(json!({"disabled": true})),
    )
    .await;
    assert_eq!(s, 403);
    let me = my_id(&t, &admin).await;
    let (s, v) = call(
        &t,
        &admin,
        "PATCH",
        format!("/api/v1/users/{me}"),
        Some(json!({"disabled": true})),
    )
    .await;
    assert_eq!(s, 422, "{v}");

    let (s, v) = call(
        &t,
        &admin,
        "PATCH",
        format!("/api/v1/users/{id}"),
        Some(json!({"disabled": true})),
    )
    .await;
    assert_eq!((s, v["disabled"].as_bool()), (200, Some(true)), "{v}");
    // Their session is over, and their password no longer works.
    let (s, _) = call(&t, &theirs, "GET", "/api/v1/auth/me", None).await;
    assert_eq!(s, 401);
    let (s, v, _) = req("POST", "/api/v1/auth/login")
        .json(json!({"username": "carol", "password": CAROL_PW}))
        .send(&t)
        .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (401, Some("invalid_credentials")),
        "{v}"
    );
    // Still listed, so their name stays on what they logged.
    let (_, users) = call(&t, &admin, "GET", "/api/v1/users", None).await;
    let c = users
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "carol")
        .unwrap();
    assert_eq!(c["disabled"], true);

    let (s, v) = call(
        &t,
        &admin,
        "PATCH",
        format!("/api/v1/users/{id}"),
        Some(json!({"disabled": false})),
    )
    .await;
    assert_eq!((s, v["disabled"].as_bool()), (200, Some(false)), "{v}");
    age_throttle(&t, "carol").await;
    login(&t, "carol", CAROL_PW).await;
}

#[tokio::test]
async fn a_disabled_admin_doesnt_count_towards_the_last_admin() {
    let Some(t) = setup().await else { return };
    let admin = login(&t, "admin", ADMIN_PW).await;
    let id = carol(&t, &admin, true).await;
    let (s, v) = call(
        &t,
        &admin,
        "PATCH",
        format!("/api/v1/users/{id}"),
        Some(json!({"disabled": true})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    let me = my_id(&t, &admin).await;
    let (s, v) = call(
        &t,
        &admin,
        "PATCH",
        format!("/api/v1/users/{me}"),
        Some(json!({"is_admin": false})),
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("last_admin")),
        "{v}"
    );
}

#[tokio::test]
async fn an_admin_sees_and_ends_another_persons_sessions() {
    let Some(t) = setup().await else { return };
    let admin = login(&t, "admin", ADMIN_PW).await;
    let id = carol(&t, &admin, false).await;
    let theirs = login(&t, "carol", CAROL_PW).await;
    let (s, list) = call(
        &t,
        &admin,
        "GET",
        format!("/api/v1/auth/sessions?user_id={id}"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{list}");
    let sid = list[0]["id"].as_str().unwrap().to_owned();
    let (s, _) = call(
        &t,
        &admin,
        "DELETE",
        format!("/api/v1/auth/sessions/{sid}"),
        None,
    )
    .await;
    assert_eq!(s, 204);
    let (s, _) = call(&t, &theirs, "GET", "/api/v1/auth/me", None).await;
    assert_eq!(s, 401);
}

#[tokio::test]
async fn a_birth_cant_move_after_what_was_logged() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await; // born 2026-11-01T04:30Z
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/diapers",
        Some(json!({"child_id": kid, "kind": "wet", "at": "2026-11-01T06:00:00Z"})),
    )
    .await;
    assert_eq!(s, 201, "{v}");
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/children/{kid}"),
        Some(json!({"born_at": "2026-11-02T00:00:00Z"})),
    )
    .await;
    assert_eq!(s, 422, "{v}");
    assert!(
        v["error"]["details"]["fields"]["born_at"].is_string(),
        "{v}"
    );
    // Earlier, or a name fix, is fine.
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/children/{kid}"),
        Some(json!({"born_at": "2026-11-01T04:00:00Z", "name": "Robin Jo"})),
    )
    .await;
    assert_eq!((s, v["name"].as_str()), (200, Some("Robin Jo")), "{v}");
}

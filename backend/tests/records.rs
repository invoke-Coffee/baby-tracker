//! Iteration 3: children, diapers and the patterns every care record shares.

mod common;

use std::time::Duration;

use axum::http::header;
use baby_tracker::db::{self, Ts};
use common::*;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use uuid::Uuid;

async fn diaper(t: &T, cookie: &str, child: &str, body: Value) -> (u16, Value) {
    let mut b = body;
    b["child_id"] = json!(child);
    let (s, v, _) = req("POST", "/api/v1/diapers")
        .json(b)
        .cookie(cookie)
        .send(t)
        .await;
    (s, v)
}

async fn history(t: &T, id: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT operation FROM record_history WHERE record_id = $1 ORDER BY id")
        .bind(Uuid::parse_str(id).unwrap())
        .fetch_all(&t.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn children_admin_and_validation() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (s, list, _) = req("GET", "/api/v1/children").cookie(&admin).send(&t).await;
    assert_eq!((s, list[0]["id"].as_str().unwrap()), (200, child.as_str()));
    assert_eq!(list[0]["gestational_age_days"], 275);

    let (s, b, _) = req("POST", "/api/v1/children")
        .json(json!({"name": "", "born_at": "2999-01-01T00:00:00Z", "sex": "male", "gestational_age_days": 50}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 422, "{b}");

    let (s, b, _) = req("PATCH", format!("/api/v1/children/{child}"))
        .json(json!({"name": "Robin Q", "gestational_age_days": null}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(
        (s, b["name"].clone(), b["gestational_age_days"].clone()),
        (200, json!("Robin Q"), Value::Null)
    );
}

#[tokio::test]
async fn repeating_a_create_returns_the_same_record() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let id = Uuid::new_v4().to_string();
    let body = json!({"id": id, "kind": "wet", "at": "2026-11-20T03:00:00Z"});
    let (s1, first) = diaper(&t, &admin, &child, body.clone()).await;
    let (s2, again) = diaper(&t, &admin, &child, body.clone()).await;
    assert_eq!((s1, s2), (201, 200));
    assert_eq!(first, again);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM diapers")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);

    // The same id for another child is a conflict, not a silent overwrite.
    let (s, other, _) = req("POST", "/api/v1/children")
        .json(json!({"name": "Twin", "born_at": "2026-11-01T04:31:00Z", "sex": "male"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 201);
    let (s, b) = diaper(&t, &admin, other["id"].as_str().unwrap(), body).await;
    assert_eq!((s, b["error"]["code"].clone()), (409, json!("id_conflict")));

    // No id: the server makes one, and `at` defaults to now.
    let (s, d) = diaper(&t, &admin, &child, json!({"kind": "both", "color": "pale"})).await;
    assert_eq!((s, d["color"].clone()), (201, json!("pale")));

    let (s, b) = diaper(
        &t,
        &admin,
        &child,
        json!({"kind": "wet", "at": "2999-01-01T00:00:00Z"}),
    )
    .await;
    assert_eq!(
        (s, b["error"]["code"].clone()),
        (422, json!("validation_failed"))
    );
    let (s, _) = diaper(
        &t,
        &admin,
        &Uuid::new_v4().to_string(),
        json!({"kind": "wet"}),
    )
    .await;
    assert_eq!(s, 422, "unknown child");
}

#[tokio::test]
async fn stale_patch_is_an_edit_conflict() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (_, d) = diaper(&t, &admin, &child, json!({"kind": "wet"})).await;
    let id = d["id"].as_str().unwrap();
    let seen = d["updated_at"].clone();

    let (s, edited, _) = req("PATCH", format!("/api/v1/diapers/{id}"))
        .json(json!({"updated_at": seen, "kind": "both", "note": "blowout"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(
        (s, edited["kind"].clone()),
        (200, json!("both")),
        "{edited}"
    );
    assert_ne!(edited["updated_at"], seen);

    // Another phone still holds the old updated_at.
    let (s, b, _) = req("PATCH", format!("/api/v1/diapers/{id}"))
        .json(json!({"updated_at": seen, "kind": "dirty"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["code"].clone()),
        (409, json!("edit_conflict"))
    );
    assert_eq!(b["error"]["details"]["current"]["kind"], "both");

    // A no-op edit writes no history; `null` clears.
    let (s, _, _) = req("PATCH", format!("/api/v1/diapers/{id}"))
        .json(json!({"updated_at": edited["updated_at"], "kind": "both"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 200);
    let (_, cleared, _) = req("PATCH", format!("/api/v1/diapers/{id}"))
        .json(json!({"updated_at": edited["updated_at"], "note": null}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(cleared["note"], Value::Null);
    assert_eq!(history(&t, id).await, ["update", "update"]);

    let (before, after): (Value, Value) = sqlx::query_as(
        "SELECT before, after FROM record_history WHERE record_id = $1 ORDER BY id LIMIT 1",
    )
    .bind(Uuid::parse_str(id).unwrap())
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(
        (before["kind"].clone(), after["kind"].clone()),
        (json!("wet"), json!("both"))
    );
}

#[tokio::test]
async fn delete_trash_restore() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (_, d) = diaper(&t, &admin, &child, json!({"kind": "dirty"})).await;
    let id = d["id"].as_str().unwrap();

    assert_eq!(
        req("DELETE", format!("/api/v1/diapers/{id}"))
            .cookie(&admin)
            .send(&t)
            .await
            .0,
        204
    );
    assert_eq!(
        req("DELETE", format!("/api/v1/diapers/{id}"))
            .cookie(&admin)
            .send(&t)
            .await
            .0,
        204,
        "twice is fine"
    );
    let (_, tl, _) = req("GET", format!("/api/v1/children/{child}/timeline"))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(
        tl["items"].as_array().unwrap().len(),
        0,
        "gone from the timeline"
    );
    let (_, status, _) = req("GET", format!("/api/v1/children/{child}/status"))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(status["last_diaper"], Value::Null);

    let (_, trash, _) = req("GET", "/api/v1/trash").cookie(&admin).send(&t).await;
    assert_eq!(
        (trash[0]["type"].clone(), trash[0]["id"].as_str().unwrap()),
        (json!("diaper"), id)
    );

    // Edits need a live record.
    let (s, _, _) = req("PATCH", format!("/api/v1/diapers/{id}"))
        .json(json!({"updated_at": d["updated_at"], "kind": "wet"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 404);

    let (s, r, _) = req("POST", format!("/api/v1/diapers/{id}/restore"))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!((s, r["deleted_at"].clone()), (200, Value::Null));
    let (_, tl, _) = req("GET", format!("/api/v1/children/{child}/timeline"))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(tl["items"][0]["id"].as_str().unwrap(), id);
    assert_eq!(history(&t, id).await, ["delete", "restore"]);
    let missing = Uuid::new_v4();
    assert_eq!(
        req("POST", format!("/api/v1/diapers/{missing}/restore"))
            .cookie(&admin)
            .send(&t)
            .await
            .0,
        404
    );
}

#[tokio::test]
async fn history_is_in_the_same_transaction() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (_, d) = diaper(&t, &admin, &child, json!({"kind": "wet"})).await;
    let id: Uuid = d["id"].as_str().unwrap().parse().unwrap();
    let seen: Ts = serde_json::from_value(d["updated_at"].clone()).unwrap();

    // A user id that doesn't exist makes the history insert fail (foreign key)
    // after the diaper UPDATE has run: neither may survive.
    let ghost = Uuid::new_v4();
    let mut tx = t.pool.begin().await.unwrap();
    let changes = db::diapers::Changes {
        kind: Some(db::diapers::Kind::Dirty),
        ..Default::default()
    };
    let err = db::diapers::update(&mut tx, ghost, id, seen, changes).await;
    assert!(err.is_err(), "history insert should fail");
    drop(tx);

    let kind: String = sqlx::query_scalar("SELECT kind::text FROM diapers WHERE id = $1")
        .bind(id)
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(kind, "wet", "the edit was rolled back with its history");
    assert!(history(&t, &id.to_string()).await.is_empty());
}

#[tokio::test]
async fn purge_removes_only_old_deletes() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let mut ids = vec![];
    for _ in 0..3 {
        let (_, d) = diaper(&t, &admin, &child, json!({"kind": "wet"})).await;
        ids.push(d["id"].as_str().unwrap().to_owned());
    }
    for id in &ids[..2] {
        req("DELETE", format!("/api/v1/diapers/{id}"))
            .cookie(&admin)
            .send(&t)
            .await;
    }
    as_owner(
        &t,
        "UPDATE diapers SET deleted_at = now() - interval '31 days' WHERE id = $1",
        &ids[0],
    )
    .await;
    as_owner(
        &t,
        "UPDATE diapers SET deleted_at = now() - interval '29 days' WHERE id = $1",
        &ids[1],
    )
    .await;

    let purged = db::diapers::purge(&t.pool, 30).await.unwrap();
    assert_eq!(purged, 1);
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM diapers ORDER BY created_at")
        .fetch_all(&t.pool)
        .await
        .unwrap();
    let left: Vec<String> = left.iter().map(Uuid::to_string).collect();
    assert_eq!(
        left,
        ids[1..].to_vec(),
        "the 29-day delete and the live record stay"
    );
    let (_, trash, _) = req("GET", "/api/v1/trash").cookie(&admin).send(&t).await;
    assert_eq!(trash.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn timeline_pages_newest_first() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    for h in 0..5 {
        diaper(
            &t,
            &admin,
            &child,
            json!({"kind": "wet", "at": format!("2026-11-20T0{h}:00:00Z")}),
        )
        .await;
    }
    let mut seen = vec![];
    let mut cursor: Option<String> = None;
    loop {
        let q = cursor
            .as_ref()
            .map(|c| format!("&cursor={c}"))
            .unwrap_or_default();
        let (s, page, _) = req(
            "GET",
            format!("/api/v1/children/{child}/timeline?limit=2{q}"),
        )
        .cookie(&admin)
        .send(&t)
        .await;
        assert_eq!(s, 200, "{page}");
        for i in page["items"].as_array().unwrap() {
            assert_eq!(i["type"], "diaper");
            seen.push(i["at"].as_str().unwrap().to_owned());
        }
        match page["next_cursor"].as_str() {
            Some(c) => cursor = Some(c.to_owned()),
            None => break,
        }
    }
    let want: Vec<String> = (0..5)
        .rev()
        .map(|h| format!("2026-11-20T0{h}:00:00Z"))
        .collect();
    assert_eq!(seen, want);

    let (s, _, _) = req(
        "GET",
        format!("/api/v1/children/{child}/timeline?cursor=garbage"),
    )
    .cookie(&admin)
    .send(&t)
    .await;
    assert_eq!(s, 422);
    let (_, p, _) = req(
        "GET",
        format!("/api/v1/diapers?child_id={child}&from=2026-11-20T03:00:00Z"),
    )
    .cookie(&admin)
    .send(&t)
    .await;
    assert_eq!(p["items"].as_array().unwrap().len(), 2, "from filter");
}

#[tokio::test]
async fn changes_reach_the_event_bus_only_on_commit() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let mut rx = t.state.events.subscribe();
    baby_tracker::events::spawn_listener(t.pool.clone(), t.state.events.clone());
    // The listener announces itself with a resync once LISTEN is active.
    let first = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("listener up")
        .unwrap();
    assert_eq!(&*first, baby_tracker::events::RESYNC);

    // Rolled back: no event.
    let mut tx = t.pool.begin().await.unwrap();
    let new = db::diapers::New {
        id: Uuid::new_v4(),
        child_id: child.parse().unwrap(),
        at: Ts::now(),
        kind: db::diapers::Kind::Wet,
        color: None,
        consistency: None,
        note: None,
    };
    let me: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    db::diapers::create(&mut tx, me, new).await.unwrap();
    tx.rollback().await.unwrap();

    let (_, d) = diaper(&t, &admin, &child, json!({"kind": "dirty"})).await;
    let got = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("event within 2 s")
        .unwrap();
    let ev: Value = serde_json::from_str(&got).unwrap();
    assert_eq!(
        ev,
        json!({"type": "diaper.created", "child_id": child, "id": d["id"]}),
        "the rolled-back create sent nothing"
    );

    req(
        "DELETE",
        format!("/api/v1/diapers/{}", d["id"].as_str().unwrap()),
    )
    .cookie(&admin)
    .send(&t)
    .await;
    let got = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(got.contains("diaper.deleted"), "{got}");
}

#[tokio::test]
async fn sse_endpoint_streams() {
    let Some(t) = setup().await else { return };
    let (admin, _) = with_child(&t).await;
    let (status, body) = stream_first_frame(&t, &admin).await;
    assert_eq!(status, 200);
    assert!(body.contains(r#"data: {"type":"hello"}"#), "{body}");
}

async fn stream_first_frame(t: &T, cookie: &str) -> (u16, String) {
    use tower::ServiceExt;
    let r = axum::http::Request::get("/api/v1/events")
        .header(header::COOKIE, cookie)
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = t.router.clone().oneshot(r).await.unwrap();
    assert_eq!(resp.headers()[header::CONTENT_TYPE], "text/event-stream");
    let status = resp.status().as_u16();
    let mut body = resp.into_body();
    let frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
        .await
        .expect("a frame")
        .unwrap()
        .unwrap();
    (
        status,
        String::from_utf8_lossy(frame.data_ref().unwrap()).into_owned(),
    )
}

#[tokio::test]
async fn a_stream_ends_when_its_session_is_revoked() {
    use tower::ServiceExt;
    let Some(t) = setup().await else { return };
    let mut rx = t.state.events.subscribe();
    baby_tracker::events::spawn_listener(t.pool.clone(), t.state.events.clone());
    tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("listener up")
        .unwrap();
    let mine = login(&t, "admin", ADMIN_PW).await;
    let other = login(&t, "admin", ADMIN_PW).await;
    let open = |c: String| {
        let router = t.router.clone();
        async move {
            let r = axum::http::Request::get("/api/v1/events")
                .header(header::COOKIE, c)
                .body(axum::body::Body::empty())
                .unwrap();
            router.oneshot(r).await.unwrap().into_body()
        }
    };
    let mut kept = open(other.clone()).await;
    let mut gone = open(mine.clone()).await;
    for b in [&mut kept, &mut gone] {
        b.frame().await.unwrap().unwrap(); // hello
    }
    // Sign out `mine`: its stream ends; the other session's carries on.
    let (s, _, _) = req("POST", "/api/v1/auth/logout")
        .cookie(&mine)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    let end = tokio::time::timeout(Duration::from_secs(5), gone.frame())
        .await
        .expect("the revoked stream ends");
    assert!(end.is_none(), "no more frames");
    // The trigger's message isn't forwarded, and `kept` still gets changes.
    let (s, _, _) = req("POST", "/api/v1/children")
        .json(json!({"name": "Robin", "born_at": "2026-11-01T04:30:00Z", "gestational_age_days": 275, "sex": "female"}))
        .cookie(&other)
        .send(&t)
        .await;
    assert_eq!(s, 201);
    let frame = tokio::time::timeout(Duration::from_secs(5), kept.frame())
        .await
        .expect("still streaming")
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(frame.data_ref().unwrap()).into_owned();
    assert!(
        text.contains("child.created") && !text.contains("sessions"),
        "{text}"
    );
}

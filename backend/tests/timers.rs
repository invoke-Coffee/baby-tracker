//! Iteration 4: timers (sleep, breast feed, pump), bottles, settings, status.

mod common;

use baby_tracker::{
    db::{self, Ts},
    domain::night,
};
use common::*;
use serde_json::{Value, json};
use sqlx::Connection;
use uuid::Uuid;

async fn post(t: &T, c: &str, path: &str, body: Value) -> (u16, Value) {
    let (s, v, _) = req("POST", path).json(body).cookie(c).send(t).await;
    (s, v)
}

async fn get(t: &T, c: &str, path: &str) -> Value {
    let (s, v, _) = req("GET", path).cookie(c).send(t).await;
    assert_eq!(s, 200, "{path}: {v}");
    v
}

fn ago(min: i64) -> String {
    (jiff::Timestamp::now() - jiff::SignedDuration::from_mins(min)).to_string()
}

async fn second_user(t: &T, admin: &str) -> String {
    let (s, b) = post(
        t,
        admin,
        "/api/v1/users",
        json!({"username": "alex", "display_name": "Alex", "password": "another long password", "is_admin": false}),
    )
    .await;
    assert_eq!(s, 201, "{b}");
    login(t, "alex", "another long password").await
}

#[tokio::test]
async fn two_concurrent_starts_give_one_timer_and_one_409() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    for path in ["/api/v1/sleeps/start", "/api/v1/feeds/start"] {
        let body = json!({"child_id": child, "side": "left"});
        let (a, b) = tokio::join!(
            post(&t, &admin, path, body.clone()),
            post(&t, &admin, path, body.clone())
        );
        let mut statuses = [a.0, b.0];
        statuses.sort();
        assert_eq!(statuses, [201, 409], "{path}: {a:?} {b:?}");
        let (won, lost) = if a.0 == 201 { (a.1, b.1) } else { (b.1, a.1) };
        assert_eq!(lost["error"]["code"], "timer_already_running");
        assert_eq!(
            lost["error"]["details"]["running"]["id"], won["id"],
            "{path}"
        );
    }
    let n: i64 =
        sqlx::query_scalar("SELECT (SELECT count(*) FROM sleeps) + (SELECT count(*) FROM feeds)")
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(n, 2);
}

#[tokio::test]
async fn a_repeated_start_with_the_same_id_is_not_a_conflict() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let id = Uuid::new_v4();
    let body = json!({"id": id, "child_id": child, "started_at": ago(10)});
    let (s1, a) = post(&t, &admin, "/api/v1/sleeps/start", body.clone()).await;
    let (s2, b) = post(&t, &admin, "/api/v1/sleeps/start", body).await;
    assert_eq!((s1, s2), (201, 200));
    assert_eq!(a, b);
    // A queued stop sent twice is fine too.
    let stop = format!("/api/v1/sleeps/{id}/stop");
    let (s1, a) = post(&t, &admin, &stop, json!({})).await;
    let (s2, b) = post(&t, &admin, &stop, json!({"ended_at": ago(0)})).await;
    assert_eq!((s1, s2), (200, 200));
    assert_eq!(
        a["ended_at"], b["ended_at"],
        "the second stop changes nothing"
    );
}

#[tokio::test]
async fn a_bottle_is_always_finished() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (s, f) = post(
        &t,
        &admin,
        "/api/v1/feeds",
        json!({"child_id": child, "kind": "bottle", "amount_ml": 90, "leftover_ml": 15, "milk_type": "formula", "started_at": ago(5)}),
    )
    .await;
    assert_eq!(s, 201, "{f}");
    assert_eq!(
        f["ended_at"], f["started_at"],
        "ended_at defaults to the start"
    );
    // The schema refuses a bottle without ended_at, whatever the API does.
    let mut own = sqlx::PgConnection::connect(&t.owner).await.unwrap();
    let r = sqlx::query(
        "INSERT INTO feeds (child_id, kind, started_at, amount_ml, breast_milk_ml, formula_ml, created_by)
         SELECT $1, 'bottle', now(), 90, 0, 90, id FROM users LIMIT 1",
    )
    .bind(Uuid::parse_str(&child).unwrap())
    .execute(&mut own)
    .await;
    assert!(r.unwrap_err().to_string().contains("check constraint"));
    // Leftover more than prepared, and no milk type, are refused.
    for bad in [
        json!({"amount_ml": 60, "leftover_ml": 70, "milk_type": "formula"}),
        json!({"amount_ml": 60}),
        json!({"amount_ml": 60, "milk_type": "formula", "side": "left"}),
    ] {
        let mut b = bad.clone();
        b["child_id"] = json!(child);
        b["kind"] = json!("bottle");
        let (s, v) = post(&t, &admin, "/api/v1/feeds", b).await;
        assert_eq!(s, 422, "{bad}: {v}");
    }
}

#[tokio::test]
async fn stopping_before_the_start_is_rejected() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (_, sleep) = post(
        &t,
        &admin,
        "/api/v1/sleeps/start",
        json!({"child_id": child, "started_at": ago(10)}),
    )
    .await;
    let (_, feed) = post(
        &t,
        &admin,
        "/api/v1/feeds/start",
        json!({"child_id": child, "side": "left", "started_at": ago(10)}),
    )
    .await;
    let (_, pump) = post(
        &t,
        &admin,
        "/api/v1/pumps/start",
        json!({"started_at": ago(10)}),
    )
    .await;
    for (kind, r) in [("sleeps", &sleep), ("feeds", &feed), ("pumps", &pump)] {
        let (s, v) = post(
            &t,
            &admin,
            &format!("/api/v1/{kind}/{}/stop", r["id"].as_str().unwrap()),
            json!({"ended_at": ago(20)}),
        )
        .await;
        assert_eq!(s, 422, "{kind}: {v}");
    }
    // And a finished sleep in the wrong order.
    let (s, _) = post(
        &t,
        &admin,
        "/api/v1/sleeps",
        json!({"child_id": child, "started_at": ago(10), "ended_at": ago(20)}),
    )
    .await;
    assert_eq!(s, 422);
}

#[tokio::test]
async fn breast_feed_switch_pause_resume_stop() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (s, f) = post(
        &t,
        &admin,
        "/api/v1/feeds/start",
        json!({"child_id": child, "side": "left", "started_at": ago(30)}),
    )
    .await;
    assert_eq!(s, 201, "{f}");
    let id = f["id"].as_str().unwrap().to_owned();
    let act = |a: &'static str, body: Value| {
        let (t, admin, id) = (&t, admin.clone(), id.clone());
        async move { post(t, &admin, &format!("/api/v1/feeds/{id}/{a}"), body).await }
    };
    let (s, f) = act("switch", json!({"at": ago(20)})).await;
    assert_eq!(
        (s, f["segments"].as_array().unwrap().len()),
        (200, 2),
        "{f}"
    );
    let (_, f) = act("pause", json!({"at": ago(15)})).await;
    assert!(
        f["segments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| !s["ended_at"].is_null())
    );
    let (_, f) = act("resume", json!({"side": "left", "at": ago(10)})).await;
    assert_eq!(f["segments"][2]["side"], "left");
    let (s, f) = act("stop", json!({"ended_at": ago(5)})).await;
    assert_eq!(s, 200);
    assert_eq!(f["ended_at"], f["segments"][2]["ended_at"]);
    // Stopped: no more actions, but a repeated stop is fine.
    let (s, v) = act("switch", json!({})).await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("timer_not_running"))
    );
    assert_eq!(act("stop", json!({})).await.0, 200);

    // The next feed's suggested side: the last one started left, so right.
    let st = get(&t, &admin, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["suggested_side"], "right");
    // Under "the side it ended on", it's left again.
    let (s, _, _) = req("PATCH", "/api/v1/settings")
        .json(json!({"side_suggestion": "last_ended"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 200);
    let st = get(&t, &admin, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["suggested_side"], "left");
}

#[tokio::test]
async fn a_past_breast_feed_checks_its_sides() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (s, f) = post(&t, &admin, "/api/v1/feeds", json!({"child_id": child, "kind": "breast", "started_at": ago(60), "ended_at": ago(40), "side": "right"})).await;
    assert_eq!(s, 201, "{f}");
    assert_eq!(f["segments"][0]["side"], "right");
    let (s, v) = post(
        &t,
        &admin,
        "/api/v1/feeds",
        json!({"child_id": child, "kind": "breast", "started_at": ago(60), "ended_at": ago(40),
        "segments": [{"side": "left", "started_at": ago(60), "ended_at": ago(30)}]}),
    )
    .await;
    assert_eq!(s, 422, "a side past the feed's end: {v}");
    let (s, _) = post(
        &t,
        &admin,
        "/api/v1/feeds",
        json!({"child_id": child, "kind": "breast", "started_at": ago(60)}),
    )
    .await;
    assert_eq!(s, 422, "a past breast feed needs an end");
}

#[tokio::test]
async fn pumps_are_one_per_person() {
    let Some(t) = setup().await else { return };
    let (admin, _child) = with_child(&t).await;
    let alex = second_user(&t, &admin).await;
    assert_eq!(
        post(&t, &admin, "/api/v1/pumps/start", json!({})).await.0,
        201
    );
    assert_eq!(
        post(&t, &alex, "/api/v1/pumps/start", json!({})).await.0,
        201
    );
    let (s, v) = post(&t, &admin, "/api/v1/pumps/start", json!({})).await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("timer_already_running"))
    );
    let running = v["error"]["details"]["running"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, p) = post(
        &t,
        &admin,
        &format!("/api/v1/pumps/{running}/stop"),
        json!({"left_ml": 60, "right_ml": 45}),
    )
    .await;
    assert_eq!((s, p["left_ml"].as_i64()), (200, Some(60)));
    let (s, _) = post(
        &t,
        &alex,
        "/api/v1/pumps",
        json!({"started_at": ago(30), "ended_at": ago(10), "total_ml": 100, "left_ml": 5}),
    )
    .await;
    assert_eq!(s, 422, "both sides and a total");
}

#[tokio::test]
async fn sleeps_are_tagged_and_retagged() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    // Toronto 20:00 (night) and 14:00 (nap), on 2026-11-20 (EST, UTC-5).
    let (_, night) = post(&t, &admin, "/api/v1/sleeps", json!({"child_id": child, "started_at": "2026-11-21T01:00:00Z", "ended_at": "2026-11-21T06:00:00Z"})).await;
    let (_, nap) = post(&t, &admin, "/api/v1/sleeps", json!({"child_id": child, "started_at": "2026-11-20T19:00:00Z", "ended_at": "2026-11-20T20:00:00Z"})).await;
    let (_, by_hand) = post(&t, &admin, "/api/v1/sleeps", json!({"child_id": child, "started_at": "2026-11-20T19:30:00Z", "ended_at": "2026-11-20T20:00:00Z", "kind": "night"})).await;
    assert_eq!(
        (night["kind"].as_str(), nap["kind"].as_str()),
        (Some("night"), Some("nap"))
    );
    assert_eq!(by_hand["kind_overridden"], true);

    // A window of 13:00-15:00 makes the 14:00 one a "night" and the 20:00 one a nap;
    // the hand-tagged one keeps its tag.
    let (s, _, _) = req("PATCH", "/api/v1/settings")
        .json(json!({"night_start": "13:00", "night_end": "15:00"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 200);
    let kinds: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, kind::text FROM sleeps")
        .fetch_all(&t.pool)
        .await
        .unwrap();
    let kind = |v: &Value| {
        let id = Uuid::parse_str(v["id"].as_str().unwrap()).unwrap();
        kinds.iter().find(|k| k.0 == id).unwrap().1.clone()
    };
    assert_eq!(
        (
            kind(&night).as_str(),
            kind(&nap).as_str(),
            kind(&by_hand).as_str()
        ),
        ("nap", "night", "night")
    );

    // Editing a sleep's start re-tags it; clearing the hand tag goes back to auto.
    let (s, v, _) = req(
        "PATCH",
        format!("/api/v1/sleeps/{}", by_hand["id"].as_str().unwrap()),
    )
    .json(json!({"updated_at": by_hand["updated_at"], "kind": null}))
    .cookie(&admin)
    .send(&t)
    .await;
    assert_eq!(
        (s, v["kind"].as_str(), v["kind_overridden"].as_bool()),
        (200, Some("night"), Some(false)),
        "{v}"
    );
}

#[tokio::test]
async fn the_sql_retag_agrees_with_the_rust_one() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let tz = jiff::tz::TimeZone::get("America/Toronto").unwrap();
    // Every 30 minutes over two days spanning the fall DST change, for two windows.
    let start = "2026-11-01T12:00:00Z".parse::<jiff::Timestamp>().unwrap();
    let times: Vec<jiff::Timestamp> = (0..96)
        .map(|i| start + jiff::SignedDuration::from_mins(30 * i))
        .collect();
    for (i, at) in times.iter().enumerate() {
        let b = json!({"child_id": child, "started_at": at.to_string(), "ended_at": (*at + jiff::SignedDuration::from_mins(1)).to_string()});
        let (s, v) = post(&t, &admin, "/api/v1/sleeps", b).await;
        assert_eq!(s, 201, "{i}: {v}");
    }
    for (a, b) in [("19:00", "07:00"), ("13:00", "15:30")] {
        let (s, _, _) = req("PATCH", "/api/v1/settings")
            .json(json!({"night_start": a, "night_end": b}))
            .cookie(&admin)
            .send(&t)
            .await;
        assert_eq!(s, 200);
        let rows: Vec<(Ts, String)> = sqlx::query_as("SELECT started_at, kind::text FROM sleeps")
            .fetch_all(&t.pool)
            .await
            .unwrap();
        let (ta, tb) = (a.parse().unwrap(), b.parse().unwrap());
        for (at, kind) in rows {
            let rust = if night::is_night(at.0, &tz, ta, tb) {
                "night"
            } else {
                "nap"
            };
            assert_eq!(kind, rust, "{a}-{b} at {}", at.0);
        }
    }
}

#[tokio::test]
async fn status_shows_timers_and_overdue() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let st = get(&t, &admin, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(
        (
            st["sleep"]["state"].as_str(),
            st["active_timers"].as_array().unwrap().len()
        ),
        (Some("awake"), 0)
    );

    post(
        &t,
        &admin,
        "/api/v1/feeds/start",
        json!({"child_id": child, "side": "right", "started_at": ago(100)}),
    )
    .await;
    post(
        &t,
        &admin,
        "/api/v1/sleeps/start",
        json!({"child_id": child, "started_at": ago(3)}),
    )
    .await;
    post(&t, &admin, "/api/v1/pumps/start", json!({})).await;
    post(&t, &admin, "/api/v1/feeds", json!({"child_id": child, "kind": "bottle", "amount_ml": 90, "milk_type": "formula", "started_at": ago(200)})).await;
    let st = get(&t, &admin, &format!("/api/v1/children/{child}/status")).await;
    let timers = st["active_timers"].as_array().unwrap();
    let by = |ty: &str| timers.iter().find(|x| x["type"] == ty).unwrap().clone();
    assert_eq!(timers.len(), 3);
    assert_eq!(
        (by("feed")["overdue"].as_bool(), by("feed")["side"].as_str()),
        (Some(true), Some("right")),
        "over 90 min"
    );
    assert_eq!(by("sleep")["overdue"], false);
    assert_eq!(st["sleep"]["state"], "asleep");
    assert_eq!(
        st["last_feed"]["kind"], "breast",
        "the running feed is the latest"
    );
    assert_eq!(st["bottle_presets_ml"], json!([90]));
    assert_eq!(
        (
            &st["last_bottle"]["formula_ml"],
            &st["last_bottle"]["milk_type"]
        ),
        (&json!(90), &json!("formula")),
        "the last bottle, though a breast feed came after it"
    );
}

#[tokio::test]
async fn timeline_merges_every_type_without_gaps() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let mut want = vec![];
    for i in 0..7 {
        let at = ago(10 * i + 5);
        let (_, d) = post(
            &t,
            &admin,
            "/api/v1/diapers",
            json!({"child_id": child, "kind": "wet", "at": at}),
        )
        .await;
        let (_, s) = post(
            &t,
            &admin,
            "/api/v1/sleeps",
            json!({"child_id": child, "started_at": ago(10 * i + 6), "ended_at": ago(10 * i + 5)}),
        )
        .await;
        let (_, f) = post(&t, &admin, "/api/v1/feeds", json!({"child_id": child, "kind": "bottle", "amount_ml": 60, "milk_type": "breast_milk", "started_at": ago(10 * i + 7)})).await;
        let (_, p) = post(
            &t,
            &admin,
            "/api/v1/pumps",
            json!({"started_at": ago(10 * i + 8), "ended_at": ago(10 * i + 7)}),
        )
        .await;
        for r in [d, s, f, p] {
            want.push(r["id"].as_str().unwrap().to_owned());
        }
    }
    let mut seen = vec![];
    let mut cursor: Option<String> = None;
    loop {
        let q = cursor
            .as_ref()
            .map(|c| format!("&cursor={c}"))
            .unwrap_or_default();
        let page = get(
            &t,
            &admin,
            &format!("/api/v1/children/{child}/timeline?limit=5{q}"),
        )
        .await;
        let items = page["items"].as_array().unwrap();
        let ats: Vec<&str> = items.iter().map(|e| e["at"].as_str().unwrap()).collect();
        assert!(
            ats.windows(2).all(|w| w[0] >= w[1]),
            "newest first: {ats:?}"
        );
        seen.extend(items.iter().map(|e| e["id"].as_str().unwrap().to_owned()));
        match page["next_cursor"].as_str() {
            Some(c) => cursor = Some(c.to_owned()),
            None => break,
        }
    }
    want.sort();
    let mut got = seen.clone();
    got.sort();
    got.dedup();
    assert_eq!((seen.len(), got), (28, want));
}

#[tokio::test]
async fn restoring_a_second_running_timer_is_refused() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    let (_, first) = post(
        &t,
        &admin,
        "/api/v1/sleeps/start",
        json!({"child_id": child, "started_at": ago(30)}),
    )
    .await;
    let first = first["id"].as_str().unwrap().to_owned();
    let (s, _, _) = req("DELETE", format!("/api/v1/sleeps/{first}"))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    assert_eq!(
        post(
            &t,
            &admin,
            "/api/v1/sleeps/start",
            json!({"child_id": child})
        )
        .await
        .0,
        201
    );
    let (s, v) = post(
        &t,
        &admin,
        &format!("/api/v1/sleeps/{first}/restore"),
        json!({}),
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("timer_already_running"))
    );
    let trash = get(&t, &admin, "/api/v1/trash").await;
    assert_eq!(trash[0]["type"], "sleep");
}

#[tokio::test]
async fn settings_are_admin_only_and_checked() {
    let Some(t) = setup().await else { return };
    let (admin, _) = with_child(&t).await;
    let alex = second_user(&t, &admin).await;
    let s = get(&t, &alex, "/api/v1/settings").await;
    assert_eq!(
        (s["night_start"].as_str(), s["time_zone"].as_str()),
        (Some("19:00"), Some("America/Toronto"))
    );
    let (code, _, _) = req("PATCH", "/api/v1/settings")
        .json(json!({"night_start": "20:00"}))
        .cookie(&alex)
        .send(&t)
        .await;
    assert_eq!(code, 403);
    for bad in [
        json!({"time_zone": "Mars/Olympus"}),
        json!({"night_start": "25:00"}),
        json!({"timer_limits_minutes": {"feed": 0, "pump": 60, "nap": 360, "night": 840}}),
    ] {
        let (code, v, _) = req("PATCH", "/api/v1/settings")
            .json(bad.clone())
            .cookie(&admin)
            .send(&t)
            .await;
        assert_eq!(code, 422, "{bad}: {v}");
    }
    let (code, v, _) = req("PATCH", "/api/v1/settings")
        .json(json!({"night_start": "7:30pm"}))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(code, 422, "{v}");
    let (code, v, _) = req("PATCH", "/api/v1/settings").json(json!({"night_start": "19:30", "units": {"weight": "lb_oz", "length": "in", "volume": "oz", "temperature": "f"}})).cookie(&admin).send(&t).await;
    assert_eq!(
        (
            code,
            v["night_start"].as_str(),
            v["units"]["volume"].as_str()
        ),
        (200, Some("19:30"), Some("oz"))
    );
    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'settings_changed'")
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(audited, 1);
    let _ = db::settings::get(&t.pool).await.unwrap();
}

#[tokio::test]
async fn a_backdated_running_sleep_older_than_a_finished_one_still_shows() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    post(
        &t,
        &admin,
        "/api/v1/sleeps",
        json!({"child_id": child, "started_at": ago(10), "ended_at": ago(5)}),
    )
    .await;
    let (s, running) = post(
        &t,
        &admin,
        "/api/v1/sleeps/start",
        json!({"child_id": child, "started_at": ago(30)}),
    )
    .await;
    assert_eq!(s, 201);
    let st = get(&t, &admin, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["sleep"]["state"], "asleep");
    assert_eq!(st["active_timers"][0]["id"], running["id"]);
    // Once stopped, "awake since" is the latest wake, not the latest start.
    let woke = ago(1);
    post(
        &t,
        &admin,
        &format!("/api/v1/sleeps/{}/stop", running["id"].as_str().unwrap()),
        json!({"ended_at": woke}),
    )
    .await;
    let st = get(&t, &admin, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["sleep"]["since"].as_str().unwrap()[..19], woke[..19]);
}

#[tokio::test]
async fn each_timer_record_can_be_read_by_id() {
    let Some(t) = setup().await else { return };
    let (admin, child) = with_child(&t).await;
    for (path, body) in [
        ("sleeps", json!({"child_id": child})),
        ("feeds", json!({"child_id": child, "side": "left"})),
        ("pumps", json!({})),
    ] {
        let (_, r) = post(&t, &admin, &format!("/api/v1/{path}/start"), body).await;
        let got = get(
            &t,
            &admin,
            &format!("/api/v1/{path}/{}", r["id"].as_str().unwrap()),
        )
        .await;
        assert_eq!(got, r, "{path}");
        let (s, _, _) = req("GET", format!("/api/v1/{path}/{}", Uuid::new_v4()))
            .cookie(&admin)
            .send(&t)
            .await;
        assert_eq!(s, 404);
    }
}

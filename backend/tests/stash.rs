//! Iteration 11: the milk stash is pumps minus the breast milk in bottles plus
//! adjustments, after any edit, delete or restore.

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

async fn stash(t: &T, c: &str) -> i64 {
    let (s, v) = call(t, c, "GET", "/api/v1/milk-stash", None).await;
    assert_eq!(s, 200, "{v}");
    v["total_ml"].as_i64().unwrap()
}

/// The same total worked out from the pump and feed lists, as a check on the stash.
async fn by_hand(t: &T, c: &str, kid: &str) -> i64 {
    let (_, pumps) = call(t, c, "GET", "/api/v1/pumps?limit=200", None).await;
    let (_, feeds) = call(
        t,
        c,
        "GET",
        format!("/api/v1/feeds?child_id={kid}&limit=200"),
        None,
    )
    .await;
    let (_, st) = call(t, c, "GET", "/api/v1/milk-stash", None).await;
    let n = |v: &Value| v.as_i64().unwrap_or(0);
    let pumped: i64 = pumps["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| !p["ended_at"].is_null())
        .map(|p| {
            if p["total_ml"].is_null() {
                n(&p["left_ml"]) + n(&p["right_ml"])
            } else {
                n(&p["total_ml"])
            }
        })
        .sum();
    let fed: i64 = feeds["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == "bottle")
        .map(|f| n(&f["breast_milk_ml"]))
        .sum();
    let adjusted: i64 = st["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["source"] == "adjustment")
        .map(|c| n(&c["delta_ml"]))
        .sum();
    pumped - fed + adjusted
}

#[tokio::test]
async fn the_stash_is_pumps_minus_bottles_after_edits_and_deletes() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    assert_eq!(stash(&t, &c).await, 0);
    let pump = |body: Value| call(&t, &c, "POST", "/api/v1/pumps", Some(body));
    let (s, p1) = pump(json!({"started_at": "2026-11-02T06:00:00Z", "ended_at": "2026-11-02T06:20:00Z", "left_ml": 60, "right_ml": 50})).await;
    assert_eq!(s, 201, "{p1}");
    let (_, p2) = pump(json!({"started_at": "2026-11-02T12:00:00Z", "ended_at": "2026-11-02T12:15:00Z", "total_ml": 100})).await;
    // A running pump has no amount yet: it doesn't count.
    let (s, _) = call(&t, &c, "POST", "/api/v1/pumps/start", Some(json!({}))).await;
    assert_eq!(s, 201);
    assert_eq!(stash(&t, &c).await, 210);

    let bottle = |amount: i32, milk: &str| {
        call(
            &t,
            &c,
            "POST",
            "/api/v1/feeds",
            Some(
                json!({"child_id": kid, "kind": "bottle", "started_at": "2026-11-02T14:00:00Z", "amount_ml": amount, "leftover_ml": 20, "milk_type": milk}),
            ),
        )
    };
    let (s, b1) = bottle(90, "breast_milk").await;
    assert_eq!(s, 201, "{b1}");
    let (_, _) = bottle(60, "formula").await;
    assert_eq!(
        stash(&t, &c).await,
        120,
        "the amount prepared comes off, not what was drunk; formula doesn't count"
    );

    // Edit the bottle, delete a pump, restore it.
    let (s, _) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/feeds/{}", b1["id"].as_str().unwrap()),
        Some(json!({"updated_at": b1["updated_at"], "amount_ml": 120})),
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(stash(&t, &c).await, 90);
    let (s, _) = call(
        &t,
        &c,
        "DELETE",
        format!("/api/v1/pumps/{}", p2["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(s, 204);
    assert_eq!(
        stash(&t, &c).await,
        0,
        "never below zero: the bottle used milk that wasn't logged as pumped"
    );
    call(
        &t,
        &c,
        "POST",
        format!("/api/v1/pumps/{}/restore", p2["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(stash(&t, &c).await, 90);
    // Edit a pump from two sides to a total.
    let (s, e) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/pumps/{}", p1["id"].as_str().unwrap()),
        Some(json!({"updated_at": p1["updated_at"], "total_ml": 140})),
    )
    .await;
    assert_eq!(s, 200, "{e}");
    assert_eq!(stash(&t, &c).await, 120);
    // A bottle switched to formula stops counting.
    let (_, b1now) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/feeds/{}", b1["id"].as_str().unwrap()),
        None,
    )
    .await;
    call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/feeds/{}", b1["id"].as_str().unwrap()),
        Some(json!({"updated_at": b1now["updated_at"], "milk_type": "formula"})),
    )
    .await;
    assert_eq!(stash(&t, &c).await, 240);

    // Adjustments: thrown out, undone, redone.
    let (s, a) = call(
        &t,
        &c,
        "POST",
        "/api/v1/milk-stash/adjust",
        Some(json!({"delta_ml": -40, "reason": " Expired "})),
    )
    .await;
    assert_eq!((s, a["reason"].as_str()), (201, Some("Expired")), "{a}");
    assert_eq!(stash(&t, &c).await, 200);
    for (bad, field) in [
        (json!({"delta_ml": 0, "reason": "x"}), "delta_ml"),
        (json!({"delta_ml": 10, "reason": " "}), "reason"),
    ] {
        let (s, e) = call(&t, &c, "POST", "/api/v1/milk-stash/adjust", Some(bad)).await;
        assert_eq!(
            (s, e["error"]["details"]["fields"][field].is_string()),
            (422, true),
            "{e}"
        );
    }
    let id = a["id"].as_str().unwrap();
    assert_eq!(
        call(
            &t,
            &c,
            "DELETE",
            format!("/api/v1/milk-stash/adjustments/{id}"),
            None
        )
        .await
        .0,
        204
    );
    assert_eq!(stash(&t, &c).await, 240);
    let (_, trash) = call(&t, &c, "GET", "/api/v1/trash", None).await;
    assert_eq!(trash[0]["type"], "stash_adjustment");
    assert_eq!(
        call(
            &t,
            &c,
            "POST",
            format!("/api/v1/milk-stash/adjustments/{id}/restore"),
            None
        )
        .await
        .0,
        200
    );
    assert_eq!(stash(&t, &c).await, 200);
    assert_eq!(stash(&t, &c).await, by_hand(&t, &c, &kid).await);

    // Newest change first; on the status strip.
    let (_, st) = call(&t, &c, "GET", "/api/v1/milk-stash", None).await;
    let sources: Vec<&str> = st["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources[0], "adjustment");
    assert!(
        sources.contains(&"pump") && !sources.contains(&"bottle"),
        "the only breast-milk bottle is formula now: {sources:?}"
    );
    let (_, status) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/status"),
        None,
    )
    .await;
    assert_eq!(status["milk_stash_ml"], 200);

    // Off: 404 feature_disabled, and gone from the status.
    let (s, _) = call(
        &t,
        &c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({"features": {"milk_stash": false, "medications": true, "milestones": false}})),
    )
    .await;
    assert_eq!(s, 200);
    let (s, e) = call(&t, &c, "GET", "/api/v1/milk-stash", None).await;
    assert_eq!(
        (s, e["error"]["code"].as_str()),
        (404, Some("feature_disabled"))
    );
    let (_, status) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/status"),
        None,
    )
    .await;
    assert!(status.get("milk_stash_ml").is_none());
}

#[tokio::test]
async fn a_bottle_can_mix_breast_milk_and_formula() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (s, _) = call(
        &t,
        &c,
        "POST",
        "/api/v1/pumps",
        Some(json!({"started_at": "2026-11-02T10:00:00Z", "ended_at": "2026-11-02T10:20:00Z", "total_ml": 200})),
    )
    .await;
    assert_eq!(s, 201);
    let (s, b) = call(
        &t,
        &c,
        "POST",
        "/api/v1/feeds",
        Some(
            json!({"child_id": kid, "kind": "bottle", "started_at": "2026-11-02T14:00:00Z",
            "breast_milk_ml": 60, "formula_ml": 30, "leftover_ml": 30}),
        ),
    )
    .await;
    assert_eq!(s, 201, "{b}");
    assert_eq!(
        (
            &b["amount_ml"],
            &b["breast_milk_ml"],
            &b["formula_ml"],
            &b["milk_type"]
        ),
        (&json!(90), &json!(60), &json!(30), &json!("mixed"))
    );
    assert_eq!(stash(&t, &c).await, 140, "only the breast milk comes off");
    assert_eq!(stash(&t, &c).await, by_hand(&t, &c, &kid).await);

    // What was drunk: the 30 ml left over is two parts breast milk, one formula.
    let (_, v) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/stats/intake?from=2026-11-02&to=2026-11-02"),
        None,
    )
    .await;
    let day = &v["items"][0];
    assert_eq!(
        (&day["breast_milk_ml"], &day["formula_ml"]),
        (&json!(40), &json!(20)),
        "{v}"
    );

    // Older clients still send one amount and a type.
    let (s, old) = call(
        &t,
        &c,
        "POST",
        "/api/v1/feeds",
        Some(json!({"child_id": kid, "kind": "bottle", "started_at": "2026-11-02T16:00:00Z", "amount_ml": 50, "milk_type": "breast_milk"})),
    )
    .await;
    assert_eq!(
        (s, &old["breast_milk_ml"], &old["formula_ml"]),
        (201, &json!(50), &json!(0)),
        "{old}"
    );
    assert_eq!(stash(&t, &c).await, 90);

    // Bad mixes.
    for (bad, field) in [
        (json!({"breast_milk_ml": 0, "formula_ml": 0}), "amount_ml"),
        (
            json!({"breast_milk_ml": -5, "formula_ml": 50}),
            "breast_milk_ml",
        ),
        (
            json!({"breast_milk_ml": 600, "formula_ml": 500}),
            "amount_ml",
        ),
        (
            json!({"breast_milk_ml": 60, "amount_ml": 60, "milk_type": "breast_milk"}),
            "amount_ml",
        ),
        (json!({"amount_ml": 60, "milk_type": "mixed"}), "milk_type"),
    ] {
        let mut body = json!({"child_id": kid, "kind": "bottle"});
        body.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let (s, e) = call(&t, &c, "POST", "/api/v1/feeds", Some(body)).await;
        assert_eq!(
            (s, e["error"]["details"]["fields"][field].is_string()),
            (422, true),
            "{e}"
        );
    }

    // Edits: one part keeps the other; a mixed bottle's total alone is refused.
    let path = format!("/api/v1/feeds/{}", b["id"].as_str().unwrap());
    let (s, e) = call(
        &t,
        &c,
        "PATCH",
        &path,
        Some(json!({"updated_at": b["updated_at"], "formula_ml": 45})),
    )
    .await;
    assert_eq!(
        (s, &e["amount_ml"], &e["milk_type"]),
        (200, &json!(105), &json!("mixed")),
        "{e}"
    );
    let (s, _) = call(
        &t,
        &c,
        "PATCH",
        &path,
        Some(json!({"updated_at": e["updated_at"], "amount_ml": 120})),
    )
    .await;
    assert_eq!(s, 422);
    let (s, e) = call(
        &t,
        &c,
        "PATCH",
        &path,
        Some(json!({"updated_at": e["updated_at"], "breast_milk_ml": 0})),
    )
    .await;
    assert_eq!(
        (s, &e["milk_type"], &e["amount_ml"]),
        (200, &json!("formula"), &json!(45)),
        "{e}"
    );
    assert_eq!(stash(&t, &c).await, 150);
    // A leftover now bigger than the bottle is refused.
    let (s, _) = call(
        &t,
        &c,
        "PATCH",
        &path,
        Some(json!({"updated_at": e["updated_at"], "formula_ml": 20})),
    )
    .await;
    assert_eq!(s, 422);
}

#[tokio::test]
async fn the_stash_never_goes_below_zero() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let bottle = |at: &str, ml: i32| {
        call(
            &t,
            &c,
            "POST",
            "/api/v1/feeds",
            Some(
                json!({"child_id": kid, "kind": "bottle", "started_at": at, "breast_milk_ml": ml, "formula_ml": 0}),
            ),
        )
    };
    let pump = |at: &str, end: &str, ml: i32| {
        call(
            &t,
            &c,
            "POST",
            "/api/v1/pumps",
            Some(json!({"started_at": at, "ended_at": end, "total_ml": ml})),
        )
    };
    // Bottles of milk that was never logged as pumped: the stash stays at 0.
    assert_eq!(bottle("2026-11-02T06:00:00Z", 90).await.0, 201);
    assert_eq!(bottle("2026-11-02T09:00:00Z", 60).await.0, 201);
    assert_eq!(stash(&t, &c).await, 0);
    // A pump afterwards counts in full, not against the 150 ml "debt".
    assert_eq!(
        pump("2026-11-02T10:00:00Z", "2026-11-02T10:20:00Z", 100)
            .await
            .0,
        201
    );
    assert_eq!(stash(&t, &c).await, 100);
    // A bottle bigger than what's there empties it.
    assert_eq!(bottle("2026-11-02T12:00:00Z", 120).await.0, 201);
    assert_eq!(stash(&t, &c).await, 0);
    assert_eq!(
        pump("2026-11-02T13:00:00Z", "2026-11-02T13:20:00Z", 80)
            .await
            .0,
        201
    );
    assert_eq!(stash(&t, &c).await, 80);
    // A pump logged later for earlier in the day fills the gap it explains.
    assert_eq!(
        pump("2026-11-02T05:00:00Z", "2026-11-02T05:20:00Z", 150)
            .await
            .0,
        201
    );
    // 150 -90 -60 = 0, +100 = 100, -120 -> 0, +80 = 80.
    assert_eq!(stash(&t, &c).await, 80);

    // Each change carries the level after it, newest first.
    let (_, v) = call(&t, &c, "GET", "/api/v1/milk-stash", None).await;
    let levels: Vec<(i64, i64)> = v["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["delta_ml"].as_i64().unwrap(),
                c["level_ml"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        levels,
        [
            (80, 80),
            (-120, 0),
            (100, 100),
            (-60, 0),
            (-90, 60),
            (150, 150)
        ]
    );

    // The Trends chart agrees.
    let (s, v) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/stats/pumping?from=2026-11-01&to=2026-11-02"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{v}");
    let stash_by_day: Vec<i64> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["stash_ml"].as_i64().unwrap())
        .collect();
    assert_eq!(stash_by_day, [0, 80]);
}

#[tokio::test]
async fn the_status_shows_the_last_pump_and_features_switch_off() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let status = |c: String| {
        let t = &t;
        let kid = kid.clone();
        async move {
            call(t, &c, "GET", format!("/api/v1/children/{kid}/status"), None)
                .await
                .1
        }
    };
    assert!(status(c.clone()).await["last_pump"].is_null());

    // Settings saved before the switches existed read as all on.
    let (_, s) = call(&t, &c, "GET", "/api/v1/settings", None).await;
    for f in ["breastfeeding", "bottles", "pumping", "sleep", "diapers"] {
        assert_eq!(s["features"][f], true, "{f}: {s}");
    }

    for (at, ml) in [("2026-11-02T06:00:00Z", 120), ("2026-11-02T09:00:00Z", 90)] {
        let (s, v) = call(
            &t,
            &c,
            "POST",
            "/api/v1/pumps",
            Some(json!({"started_at": at, "ended_at": at, "total_ml": ml})),
        )
        .await;
        assert_eq!(s, 201, "{v}");
    }
    let st = status(c.clone()).await;
    assert_eq!(st["last_pump"]["started_at"], "2026-11-02T09:00:00Z");
    assert_eq!(st["last_pump"]["total_ml"], 90);
    assert_eq!(st["milk_stash_ml"], 210);

    // A pump started now is the latest, running.
    let (s, _) = call(&t, &c, "POST", "/api/v1/pumps/start", Some(json!({}))).await;
    assert_eq!(s, 201);
    assert!(status(c.clone()).await["last_pump"]["ended_at"].is_null());

    // Pumping off: no last pump, and no stash either.
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({"features": {"milk_stash": true, "medications": true, "milestones": true,
            "breastfeeding": false, "bottles": true, "pumping": false, "sleep": false, "diapers": true}})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["features"]["breastfeeding"], false);
    assert_eq!(v["features"]["sleep"], false);
    let st = status(c.clone()).await;
    assert!(st["last_pump"].is_null(), "{st}");
    assert!(st.get("milk_stash_ml").is_none(), "{st}");
}

//! Baths: logged, edited, on the status and timeline, deleted and restored,
//! exported, and hidden from the status when the feature is off.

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

#[tokio::test]
async fn baths_are_logged_edited_and_shown_as_the_last_bath() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let status = format!("/api/v1/children/{kid}/status");
    assert!(call(&t, &c, "GET", &status, None).await.1["last_bath"].is_null());

    let (_, settings) = call(&t, &c, "GET", "/api/v1/settings", None).await;
    assert_eq!(settings["features"]["baths"], true, "missing means on");

    let mut ids = vec![];
    for at in ["2026-11-02T18:00:00Z", "2026-11-04T18:30:00Z"] {
        let (s, v) = call(
            &t,
            &c,
            "POST",
            "/api/v1/baths",
            Some(json!({"child_id": kid, "bathed_at": at, "note": " first one "})),
        )
        .await;
        assert_eq!(s, 201, "{v}");
        assert_eq!(v["note"], "first one");
        ids.push(v["id"].as_str().unwrap().to_owned());
    }
    let st = call(&t, &c, "GET", &status, None).await.1;
    assert_eq!(st["last_bath"]["bathed_at"], "2026-11-04T18:30:00Z", "{st}");

    // Not in the future.
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/baths",
        Some(json!({"child_id": kid, "bathed_at": "2999-01-01T00:00:00Z"})),
    )
    .await;
    assert_eq!(s, 422, "{v}");

    // Edit: move the newest bath earlier than the other one, and clear its note.
    let (_, newest) = call(&t, &c, "GET", format!("/api/v1/baths/{}", ids[1]), None).await;
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/baths/{}", ids[1]),
        Some(json!({"updated_at": newest["updated_at"], "bathed_at": "2026-11-01T17:00:00Z", "note": null})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert!(v["note"].is_null());
    let st = call(&t, &c, "GET", &status, None).await.1;
    assert_eq!(st["last_bath"]["id"], ids[0].as_str());

    // On the timeline; deleted, it goes to Recently deleted and back.
    let (_, tl) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/timeline?limit=50"),
        None,
    )
    .await;
    let baths: Vec<_> = tl["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "bath")
        .collect();
    assert_eq!(baths.len(), 2, "{tl}");
    let (s, _) = call(&t, &c, "DELETE", format!("/api/v1/baths/{}", ids[0]), None).await;
    assert_eq!(s, 204);
    let st = call(&t, &c, "GET", &status, None).await.1;
    assert_eq!(st["last_bath"]["id"], ids[1].as_str());
    let (_, trash) = call(&t, &c, "GET", "/api/v1/trash", None).await;
    assert!(
        trash
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["type"] == "bath" && d["id"] == ids[0].as_str()),
        "{trash}"
    );
    let (s, _) = call(
        &t,
        &c,
        "POST",
        format!("/api/v1/baths/{}/restore", ids[0]),
        None,
    )
    .await;
    assert_eq!(s, 200);

    // Exported.
    let (s, ex) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/export?format=json"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{ex}");
    assert_eq!(ex["baths"].as_array().map(Vec::len), Some(2), "{ex}");

    // Baths off: no last bath on the status.
    let mut f = settings["features"].clone();
    f["baths"] = json!(false);
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({ "features": f })),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    let st = call(&t, &c, "GET", &status, None).await.1;
    assert!(st["last_bath"].is_null(), "{st}");
}

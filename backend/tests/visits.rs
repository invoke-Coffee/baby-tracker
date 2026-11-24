//! Iteration 9: appointments, test types (seeded and custom) and results.

mod common;

use baby_tracker::db::test_types::{SeedReport, seed};
use common::*;
use serde_json::{Value, json};
use uuid::Uuid;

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

async fn types(t: &T, c: &str) -> Vec<Value> {
    call(t, c, "GET", "/api/v1/test-types", None)
        .await
        .1
        .as_array()
        .unwrap()
        .clone()
}

fn by_key<'a>(ts: &'a [Value], key: &str) -> &'a Value {
    ts.iter().find(|x| x["key"] == key).unwrap()
}

#[tokio::test]
async fn the_seed_keeps_local_edits_unless_its_version_is_higher() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let ts = types(&t, &c).await;
    assert_eq!(ts.len(), 7, "seeded at startup");
    let bili = by_key(&ts, "bilirubin").clone();
    assert_eq!(
        (bili["is_seeded"].as_bool(), bili["seed_version"].as_i64()),
        (Some(true), Some(1))
    );
    assert!(
        bili["readings"][0]["normal_low"].is_null(),
        "no normal range for bilirubin"
    );

    // Starting again changes nothing.
    let again = seed(&t.pool, include_str!("../../data/tests.json"))
        .await
        .unwrap();
    assert_eq!(
        again,
        SeedReport {
            inserted: 0,
            updated: 0,
            kept: 7
        }
    );

    // A local edit survives a restart with the same version.
    let (s, edited) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/test-types/{}", bili["id"].as_str().unwrap()),
        Some(json!({"updated_at": bili["updated_at"], "name": "Bili (our lab)"})),
    )
    .await;
    assert_eq!(s, 200, "{edited}");
    seed(&t.pool, include_str!("../../data/tests.json"))
        .await
        .unwrap();
    assert_eq!(
        by_key(&types(&t, &c).await, "bilirubin")["name"],
        "Bili (our lab)"
    );

    // A result on the reading, then a newer seed version that renames the type and
    // changes that reading's kind, and adds a type.
    let (s, r) = call(&t, &c, "POST", format!("/api/v1/children/{kid}/test-results"), Some(json!({
        "test_type_id": bili["id"], "taken_at": "2026-11-02T16:45:00Z", "values": [{"reading_key": "value", "numeric_value": 180}]}))).await;
    assert_eq!(s, 201, "{r}");
    let v2 = json!({"types": [
        {"key": "bilirubin", "version": 2, "name": "Bilirubin (v2)", "readings": [
            {"key": "value", "label": "Total bilirubin", "result_kind": "pass_fail"},
            {"key": "direct", "label": "Direct", "result_kind": "number", "unit": "µmol/L"}]},
        {"key": "ferritin", "version": 1, "name": "Ferritin", "readings": [{"key": "value", "label": "Ferritin", "result_kind": "number"}]}
    ]});
    let rep = seed(&t.pool, &v2.to_string()).await.unwrap();
    assert_eq!(
        rep,
        SeedReport {
            inserted: 1,
            updated: 1,
            kept: 0
        }
    );
    let ts = types(&t, &c).await;
    let b = by_key(&ts, "bilirubin");
    assert_eq!(
        (b["name"].as_str(), b["seed_version"].as_i64()),
        (Some("Bilirubin (v2)"), Some(2))
    );
    let value = b["readings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == "value")
        .unwrap();
    assert_eq!(
        (value["label"].as_str(), value["result_kind"].as_str()),
        (Some("Total bilirubin"), Some("number")),
        "kind kept: it has results"
    );
    assert_eq!(b["readings"].as_array().unwrap().len(), 2);

    // A custom type with a key the seed later uses is never touched.
    let (s, custom) = call(&t, &c, "POST", "/api/v1/test-types", Some(json!({"key": "vitamin_b12", "name": "B12 (ours)",
        "readings": [{"key": "value", "label": "B12", "result_kind": "number", "unit": "pmol/L", "normal_low": 150, "normal_high": 600}]}))).await;
    assert_eq!(
        (s, custom["is_seeded"].as_bool()),
        (201, Some(false)),
        "{custom}"
    );
    let rep = seed(&t.pool, &json!({"types": [{"key": "vitamin_b12", "version": 9, "name": "B12", "readings": [{"key": "value", "label": "x", "result_kind": "number"}]}]}).to_string()).await.unwrap();
    assert_eq!(rep.kept, 1);
    assert_eq!(
        by_key(&types(&t, &c).await, "vitamin_b12")["name"],
        "B12 (ours)"
    );
    let (s, dup) = call(&t, &c, "POST", "/api/v1/test-types", Some(json!({"key": "vitamin_b12", "name": "Again", "readings": [{"key": "v", "label": "v", "result_kind": "number"}]}))).await;
    assert_eq!((s, dup["error"]["code"].as_str()), (409, Some("key_taken")));
}

#[tokio::test]
async fn multi_reading_results_are_validated() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let ts = types(&t, &c).await;
    let path = format!("/api/v1/children/{kid}/test-results");
    let post = |body: Value| {
        let (t, c, path) = (&t, c.clone(), path.clone());
        async move { call(t, &c, "POST", path, Some(body)).await }
    };
    let ox = by_key(&ts, "pulse_oximetry")["id"].clone();
    let at = "2026-11-02T10:00:00Z";
    let (s, r) = post(json!({"test_type_id": ox, "taken_at": at, "values": [
        {"reading_key": "passed", "passed": true}, {"reading_key": "hand", "numeric_value": 98}, {"reading_key": "foot", "numeric_value": 97}]})).await;
    assert_eq!(s, 201, "{r}");
    let keys: Vec<&str> = r["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["reading_key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["hand", "foot", "passed"], "in the type's order");
    for (bad, why) in [
        (
            json!([{"reading_key": "hand", "numeric_value": 98}, {"reading_key": "passed", "passed": true}]),
            "foot: missing",
        ),
        (
            json!([{"reading_key": "hand", "numeric_value": 98}, {"reading_key": "foot", "numeric_value": 97}, {"reading_key": "passed", "numeric_value": 1}]),
            "passed: give passed",
        ),
        (
            json!([{"reading_key": "hand", "numeric_value": 98}, {"reading_key": "foot", "numeric_value": 97}, {"reading_key": "passed", "passed": true}, {"reading_key": "toe", "numeric_value": 1}]),
            "toe: not a reading",
        ),
    ] {
        let (s, e) = post(json!({"test_type_id": ox, "taken_at": at, "values": bad})).await;
        assert_eq!(s, 422, "{e}");
        assert!(
            e["error"]["details"]["fields"]["values"]
                .as_str()
                .unwrap()
                .starts_with(why),
            "{e}"
        );
    }
    let hearing = by_key(&ts, "hearing")["id"].clone();
    let (s, _) = post(json!({"test_type_id": hearing, "taken_at": at, "values": [{"reading_key": "left_ear", "passed": true}, {"reading_key": "right_ear", "passed": false}]})).await;
    assert_eq!(s, 201);
    let (s, _) = post(json!({"test_type_id": hearing, "taken_at": at, "values": [{"reading_key": "left_ear", "numeric_value": 1}, {"reading_key": "right_ear", "passed": false}]})).await;
    assert_eq!(s, 422);
    let apgar = by_key(&ts, "apgar")["id"].clone();
    let (s, _) = post(json!({"test_type_id": apgar, "taken_at": "2026-11-01T04:31:00Z", "values": [{"reading_key": "one_minute", "numeric_value": 11}, {"reading_key": "five_minutes", "numeric_value": 9}]})).await;
    assert_eq!(s, 422, "an Apgar score is at most 10");

    // Bilirubin: the method must be one of its own; the age is in hours.
    let bili = by_key(&ts, "bilirubin")["id"].clone();
    let (s, e) = post(json!({"test_type_id": bili, "taken_at": at, "method": "laser", "values": [{"reading_key": "value", "numeric_value": 180}]})).await;
    assert_eq!(
        (s, e["error"]["details"]["fields"]["method"].is_string()),
        (422, true)
    );
    // Born 2026-11-01T04:30Z; 36 h 15 min later is age 36 hours.
    let (s, b) = post(json!({"test_type_id": bili, "taken_at": "2026-11-02T16:45:00Z", "method": "TcB (skin)", "values": [{"reading_key": "value", "numeric_value": 180.5}]})).await;
    assert_eq!(
        (
            s,
            b["age_hours"].as_i64(),
            b["values"][0]["numeric_value"].as_f64()
        ),
        (201, Some(36), Some(180.5)),
        "{b}"
    );
    let (_, list) = call(
        &t,
        &c,
        "GET",
        format!("{path}?test_type_id={}", bili.as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(list["items"].as_array().unwrap().len(), 1);

    // Edit the values (all replaced), then a stale edit.
    let id = b["id"].as_str().unwrap();
    let (s, e) = call(&t, &c, "PATCH", format!("{path}/{id}"), Some(json!({"updated_at": b["updated_at"], "values": [{"reading_key": "value", "numeric_value": 150}]}))).await;
    assert_eq!(
        (s, e["values"][0]["numeric_value"].as_f64()),
        (200, Some(150.0)),
        "{e}"
    );
    let (s, e) = call(
        &t,
        &c,
        "PATCH",
        format!("{path}/{id}"),
        Some(json!({"updated_at": b["updated_at"], "note": "x"})),
    )
    .await;
    assert_eq!(
        (s, e["error"]["code"].as_str()),
        (409, Some("edit_conflict"))
    );

    // A reading with results can be relabelled, not removed.
    let ox_t = by_key(&types(&t, &c).await, "pulse_oximetry").clone();
    let (s, e) = call(&t, &c, "PATCH", format!("/api/v1/test-types/{}", ox.as_str().unwrap()), Some(json!({"updated_at": ox_t["updated_at"],
        "readings": [{"key": "hand", "label": "Hand", "result_kind": "number", "unit": "%"}, {"key": "passed", "label": "Passed", "result_kind": "pass_fail"}]}))).await;
    assert_eq!(
        (s, e["error"]["code"].as_str()),
        (409, Some("reading_in_use")),
        "{e}"
    );
    let (s, e) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/test-types/{}", ox.as_str().unwrap()),
        Some(json!({"updated_at": ox_t["updated_at"], "archived": true})),
    )
    .await;
    assert_eq!((s, e["archived_at"].is_null()), (200, false));
    let (_, archived) = call(&t, &c, "GET", "/api/v1/test-types?archived=true", None).await;
    assert_eq!(archived[0]["key"], "pulse_oximetry");
}

#[tokio::test]
async fn a_visit_is_a_hub_for_its_measurements_and_results() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (s, a) = call(&t, &c, "POST", "/api/v1/appointments", Some(json!({"id": Uuid::new_v4(), "child_id": kid,
        "visited_at": "2026-11-05T14:00:00Z", "provider": " Dr. Lee ", "reason": "Five-day check", "notes": ""}))).await;
    assert_eq!(
        (s, a["provider"].as_str(), a["notes"].is_null()),
        (201, Some("Dr. Lee"), true),
        "{a}"
    );
    let aid = a["id"].as_str().unwrap();

    // From the visit: no source needed, it's the doctor's.
    let (s, m) = call(
        &t,
        &c,
        "POST",
        "/api/v1/measurements",
        Some(
            json!({"child_id": kid, "measured_at": "2026-11-05T14:10:00Z",
        "type": "weight_g", "value": 3350, "appointment_id": aid}),
        ),
    )
    .await;
    assert_eq!(
        (s, m["source"].as_str(), m["appointment_id"].as_str()),
        (201, Some("doctor"), Some(aid)),
        "{m}"
    );
    let (s, e) = call(&t, &c, "POST", "/api/v1/measurements", Some(json!({"child_id": kid, "measured_at": "2026-11-05T14:10:00Z", "type": "weight_g", "value": 3350}))).await;
    assert_eq!(s, 422, "a source is needed without a visit: {e}");
    let ts = types(&t, &c).await;
    let (s, r) = call(&t, &c, "POST", format!("/api/v1/children/{kid}/test-results"), Some(json!({"test_type_id": by_key(&ts, "bilirubin")["id"],
        "taken_at": "2026-11-05T14:20:00Z", "appointment_id": aid, "values": [{"reading_key": "value", "numeric_value": 210}]}))).await;
    assert_eq!(s, 201, "{r}");

    let (s, hub) = call(&t, &c, "GET", format!("/api/v1/appointments/{aid}"), None).await;
    assert_eq!(s, 200);
    assert_eq!(
        (
            hub["measurements"].as_array().unwrap().len(),
            hub["test_results"].as_array().unwrap().len()
        ),
        (1, 1)
    );
    assert_eq!(hub["appointment"]["reason"], "Five-day check");

    // Another child's visit can't be used.
    let (_, other) = call(
        &t,
        &c,
        "POST",
        "/api/v1/children",
        Some(json!({"name": "Sam", "born_at": "2026-11-01T04:30:00Z", "sex": "male"})),
    )
    .await;
    let (s, e) = call(
        &t,
        &c,
        "POST",
        "/api/v1/measurements",
        Some(
            json!({"child_id": other["id"], "measured_at": "2026-11-05T14:10:00Z",
        "type": "weight_g", "value": 3350, "appointment_id": aid}),
        ),
    )
    .await;
    assert_eq!(
        (
            s,
            e["error"]["details"]["fields"]["appointment_id"].is_string()
        ),
        (422, true),
        "{e}"
    );

    // On the timeline; deleting the visit keeps what was recorded at it.
    let (_, tl) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/timeline"),
        None,
    )
    .await;
    let kinds: Vec<&str> = tl["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert!(
        kinds.contains(&"appointment") && kinds.contains(&"test_result"),
        "{kinds:?}"
    );
    let (s, _) = call(
        &t,
        &c,
        "DELETE",
        format!("/api/v1/appointments/{aid}"),
        None,
    )
    .await;
    assert_eq!(s, 204);
    let (_, trash) = call(&t, &c, "GET", "/api/v1/trash", None).await;
    assert_eq!(trash[0]["type"], "appointment");
    let (s, r) = call(
        &t,
        &c,
        "GET",
        format!(
            "/api/v1/children/{kid}/test-results/{}",
            r["id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!((s, r["deleted_at"].is_null()), (200, true));
    let (s, _) = call(
        &t,
        &c,
        "POST",
        format!("/api/v1/appointments/{aid}/restore"),
        None,
    )
    .await;
    assert_eq!(s, 200);
}

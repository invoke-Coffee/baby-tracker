//! Edge cases found by the 0.23.0 QA pass: bad input gets a clean 422 (never a
//! 500), times can't predate the birth, emails are unique in any case, and the
//! CSV export is safe to open in a spreadsheet.

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::*;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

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

fn field<'a>(v: &'a Value, f: &str) -> &'a Value {
    &v["error"]["details"]["fields"][f]
}

#[tokio::test]
async fn a_nul_character_is_refused_not_a_server_error() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/diapers",
        Some(json!({"child_id": kid, "kind": "wet", "note": "a\u{0}b"})),
    )
    .await;
    assert_eq!(s, 422, "{v}");
    assert!(field(&v, "note").is_string(), "{v}");

    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/children",
        Some(json!({"name": "a\u{0}b", "born_at": "2026-11-01T04:30:00Z", "sex": "female"})),
    )
    .await;
    assert_eq!(s, 422, "{v}");
    assert!(field(&v, "name").is_string(), "{v}");

    // Nested too: a reading label inside a test type.
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/test-types",
        Some(json!({"key": "nul", "name": "Nul", "readings": [{"key": "a", "label": "x\u{0}", "result_kind": "number"}]})),
    )
    .await;
    assert_eq!(s, 422, "{v}");
    assert!(field(&v, "readings[0].label").is_string(), "{v}");
}

#[tokio::test]
async fn emails_are_unique_whatever_their_case() {
    let Some(t) = setup().await else { return };
    let admin = login(&t, "admin", ADMIN_PW).await;
    let (_, me) = call(&t, &admin, "GET", "/api/v1/auth/me", None).await;
    let me_id = me["user"]["id"]
        .as_str()
        .or(me["id"].as_str())
        .unwrap()
        .to_owned();
    let (s, v) = call(
        &t,
        &admin,
        "PATCH",
        format!("/api/v1/users/{me_id}"),
        Some(json!({"email": "owner@example.com"})),
    )
    .await;
    assert_eq!(s, 200, "{v}");

    let (s, v) = call(
        &t,
        &admin,
        "POST",
        "/api/v1/users",
        Some(json!({"username": "carol", "display_name": "Carol", "password": "carol pass 123", "email": "Owner@Example.com"})),
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("email_taken")),
        "{v}"
    );

    let (s, v) = call(
        &t,
        &admin,
        "POST",
        "/api/v1/users",
        Some(json!({"username": "carol", "display_name": "Carol", "password": "carol pass 123"})),
    )
    .await;
    assert_eq!(s, 201, "{v}");
    let carol = login(&t, "carol", "carol pass 123").await;
    let (s, v) = call(
        &t,
        &carol,
        "PATCH",
        format!("/api/v1/users/{}", v["id"].as_str().unwrap()),
        Some(json!({"email": "OWNER@example.com"})),
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("email_taken")),
        "{v}"
    );
}

#[tokio::test]
async fn care_records_cant_predate_the_birth() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await; // born 2026-11-01T04:30:00Z
    let early = "2026-10-01T00:00:00Z";
    let ok = "2026-11-02T10:00:00Z";
    let (_, meds) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/medications?child_id={kid}"),
        None,
    )
    .await;
    let med = meds
        .as_array()
        .and_then(|a| a.first())
        .or(meds["items"].get(0))
        .map(|m| m["id"].clone())
        .expect("vitamin D is added for every child");
    for (path, body, f) in [
        (
            "/api/v1/diapers",
            json!({"child_id": kid, "kind": "wet", "at": early}),
            "at",
        ),
        (
            "/api/v1/sleeps",
            json!({"child_id": kid, "started_at": early, "ended_at": ok}),
            "started_at",
        ),
        (
            "/api/v1/feeds",
            json!({"child_id": kid, "kind": "bottle", "started_at": early, "breast_milk_ml": 60, "formula_ml": 0}),
            "started_at",
        ),
        (
            "/api/v1/baths",
            json!({"child_id": kid, "bathed_at": early}),
            "bathed_at",
        ),
        (
            "/api/v1/temperatures",
            json!({"child_id": kid, "temp_cc": 3700, "method": "ear", "taken_at": early}),
            "taken_at",
        ),
        (
            "/api/v1/medication-doses",
            json!({"medication_id": med, "given_at": early, "dose": 1}),
            "given_at",
        ),
    ] {
        let (s, v) = call(&t, &c, "POST", path, Some(body)).await;
        assert_eq!(s, 422, "{path}: {v}");
        assert!(field(&v, f).is_string(), "{path}: {v}");
    }

    // Pumps belong to the household and can come before the birth.
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/pumps",
        Some(json!({"started_at": early, "ended_at": early, "total_ml": 50})),
    )
    .await;
    assert_eq!(s, 201, "{v}");

    // Edits get the same check, here and for measurements and test results.
    let (s, d) = call(
        &t,
        &c,
        "POST",
        "/api/v1/diapers",
        Some(json!({"child_id": kid, "kind": "wet", "at": ok})),
    )
    .await;
    assert_eq!(s, 201, "{d}");
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/diapers/{}", d["id"].as_str().unwrap()),
        Some(json!({"updated_at": d["updated_at"], "at": early})),
    )
    .await;
    assert_eq!(s, 422, "{v}");

    let (s, m) = call(
        &t,
        &c,
        "POST",
        "/api/v1/measurements",
        Some(json!({"child_id": kid, "measured_at": ok, "type": "weight_g", "value": 3500, "source": "home"})),
    )
    .await;
    assert_eq!(s, 201, "{m}");
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/measurements/{}", m["id"].as_str().unwrap()),
        Some(json!({"updated_at": m["updated_at"], "measured_at": early})),
    )
    .await;
    assert_eq!(s, 422, "{v}");
    assert!(field(&v, "measured_at").is_string(), "{v}");

    let (_, types) = call(&t, &c, "GET", "/api/v1/test-types", None).await;
    let screen = types
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["key"] == "newborn_screening")
        .unwrap();
    let (s, r) = call(
        &t,
        &c,
        "POST",
        format!("/api/v1/children/{kid}/test-results"),
        Some(json!({"test_type_id": screen["id"], "taken_at": ok, "values": [{"reading_key": "result", "passed": true}]})),
    )
    .await;
    assert_eq!(s, 201, "{r}");
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        format!(
            "/api/v1/children/{kid}/test-results/{}",
            r["id"].as_str().unwrap()
        ),
        Some(json!({"updated_at": r["updated_at"], "taken_at": early})),
    )
    .await;
    assert_eq!(s, 422, "{v}");
    assert!(field(&v, "taken_at").is_string(), "{v}");
}

#[tokio::test]
async fn the_smallest_integer_is_refused_as_a_stash_adjustment() {
    let Some(t) = setup().await else { return };
    let c = login(&t, "admin", ADMIN_PW).await;
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/milk-stash/adjust",
        Some(json!({"delta_ml": i32::MIN, "reason": "x"})),
    )
    .await;
    assert_eq!(s, 422, "{v}");
    assert!(field(&v, "delta_ml").is_string(), "{v}");
}

#[tokio::test]
async fn bad_paths_and_queries_answer_in_the_json_error_format() {
    let Some(t) = setup().await else { return };
    let c = login(&t, "admin", ADMIN_PW).await;
    for path in [
        "/api/v1/children/not-a-uuid",
        "/api/v1/diapers",
        "/api/v1/diapers?child_id=00000000-0000-0000-0000-000000000000&limit=abc",
    ] {
        let r = Request::builder()
            .uri(path)
            .header(header::COOKIE, &c)
            .body(Body::empty())
            .unwrap();
        let resp = t.router.clone().oneshot(r).await.unwrap();
        let status = resp.status().as_u16();
        let ct = resp.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .to_owned();
        let body: Value =
            serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap_or(Value::Null);
        assert_eq!(status, 400, "{path}");
        assert!(ct.starts_with("application/json"), "{path}: {ct}");
        assert_eq!(body["error"]["code"], "invalid_body", "{path}: {body}");
        assert!(
            body["error"]["message"]
                .as_str()
                .is_some_and(|m| !m.is_empty()),
            "{path}: {body}"
        );
    }
}

#[tokio::test]
async fn an_id_used_by_one_kind_of_record_cant_be_reused_by_another() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let id = "5b0f3c1e-8f7e-4d55-9d0e-6a1c2b3d4e5f";
    let at = "2026-11-03T12:00:00Z";
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/diapers",
        Some(json!({"id": id, "child_id": kid, "kind": "wet", "at": at})),
    )
    .await;
    assert_eq!(s, 201, "{v}");
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/baths",
        Some(json!({"id": id, "child_id": kid, "bathed_at": at})),
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("id_conflict")),
        "{v}"
    );
}

#[tokio::test]
async fn test_types_take_negative_numbers_and_check_their_options() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (s, ty) = call(
        &t,
        &c,
        "POST",
        "/api/v1/test-types",
        Some(json!({"key": "cord_gas", "name": "Cord gas", "readings": [
            {"key": "be", "label": "Base excess", "result_kind": "number", "unit": "mmol/L", "normal_low": -2, "normal_high": 2}
        ]})),
    )
    .await;
    assert_eq!(s, 201, "{ty}");
    let (s, v) = call(
        &t,
        &c,
        "POST",
        format!("/api/v1/children/{kid}/test-results"),
        Some(json!({"test_type_id": ty["id"], "taken_at": "2026-11-02T10:00:00Z", "values": [{"reading_key": "be", "numeric_value": -1.5}]})),
    )
    .await;
    assert_eq!(s, 201, "{v}");

    for options in [
        json!({"max": -3}),
        json!({"max": 2.5}),
        json!("lol"),
        json!({"methods": [1, {"x": "y"}]}),
        json!({"colour": "red"}),
    ] {
        let (s, v) = call(
            &t,
            &c,
            "POST",
            "/api/v1/test-types",
            Some(json!({"key": "apgar2", "name": "Apgar 2", "readings": [
                {"key": "a", "label": "Score", "result_kind": "score", "options": options}
            ]})),
        )
        .await;
        assert_eq!(s, 422, "{options}: {v}");
    }
}

#[tokio::test]
async fn a_mixed_bottles_split_adds_up_to_what_was_drunk() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/feeds",
        Some(
            json!({"child_id": kid, "kind": "bottle", "started_at": "2026-11-03T15:00:00Z",
            "breast_milk_ml": 60, "formula_ml": 60, "leftover_ml": 21}),
        ),
    )
    .await;
    assert_eq!(s, 201, "{v}");
    let (s, v) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/stats/intake?from=2026-11-03&to=2026-11-03"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{v}");
    let day = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["bucket"] == "2026-11-03")
        .unwrap();
    assert_eq!(
        day["breast_milk_ml"].as_i64().unwrap() + day["formula_ml"].as_i64().unwrap(),
        99,
        "{day}"
    );
}

#[tokio::test]
async fn csv_times_carry_their_offset_and_formulas_are_neutralised() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (_, settings) = call(&t, &c, "GET", "/api/v1/settings", None).await;
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({"time_zone": "America/New_York", "updated_at": settings["updated_at"]})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    // 01:15 EDT and 01:15 EST, an hour apart, on the night the clocks go back.
    for (at, note) in [
        ("2026-11-01T05:15:00Z", "=1+1"),
        ("2026-11-01T06:15:00Z", "-5 ml"),
    ] {
        let (s, v) = call(
            &t,
            &c,
            "POST",
            "/api/v1/diapers",
            Some(json!({"child_id": kid, "kind": "wet", "at": at, "note": note})),
        )
        .await;
        assert_eq!(s, 201, "{v}");
    }
    let r = Request::builder()
        .uri(format!("/api/v1/children/{kid}/export?format=csv"))
        .header(header::COOKIE, &c)
        .body(Body::empty())
        .unwrap();
    let body = t
        .router
        .clone()
        .oneshot(r)
        .await
        .unwrap()
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("2026-11-01 01:15 -04:00,wet,,,'=1+1"),
        "{text}"
    );
    assert!(
        text.contains("2026-11-01 01:15 -05:00,wet,,,'-5 ml"),
        "{text}"
    );
}

#[tokio::test]
async fn the_app_pool_runs_without_jit() {
    let Some(t) = setup().await else { return };
    let jit: String = sqlx::query_scalar("SELECT current_setting('jit')")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(jit, "off");
}

#[tokio::test]
async fn moving_a_breast_feeds_times_moves_its_sides() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    // A feed left running: left 10:00–10:15, right 10:15–12:00.
    let (s, f) = call(
        &t,
        &c,
        "POST",
        "/api/v1/feeds",
        Some(json!({"child_id": kid, "kind": "breast", "started_at": "2026-11-03T10:00:00Z", "ended_at": "2026-11-03T12:00:00Z",
            "segments": [
                {"side": "left", "started_at": "2026-11-03T10:00:00Z", "ended_at": "2026-11-03T10:15:00Z"},
                {"side": "right", "started_at": "2026-11-03T10:15:00Z", "ended_at": "2026-11-03T12:00:00Z"}
            ]})),
    )
    .await;
    assert_eq!(s, 201, "{f}");
    let id = f["id"].as_str().unwrap();
    // It really ended at 10:30.
    let (s, f) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/feeds/{id}"),
        Some(json!({"updated_at": f["updated_at"], "ended_at": "2026-11-03T10:30:00Z"})),
    )
    .await;
    assert_eq!(s, 200, "{f}");
    assert_eq!(f["segments"][1]["ended_at"], "2026-11-03T10:30:00Z", "{f}");
    // And started at 09:55: the first side starts with it.
    let (s, f) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/feeds/{id}"),
        Some(json!({"updated_at": f["updated_at"], "started_at": "2026-11-03T09:55:00Z"})),
    )
    .await;
    assert_eq!(s, 200, "{f}");
    assert_eq!(
        f["segments"][0]["started_at"], "2026-11-03T09:55:00Z",
        "{f}"
    );
    // Shortened to before the second side: that side goes.
    let (s, f) = call(
        &t,
        &c,
        "PATCH",
        format!("/api/v1/feeds/{id}"),
        Some(json!({"updated_at": f["updated_at"], "ended_at": "2026-11-03T10:10:00Z"})),
    )
    .await;
    assert_eq!(s, 200, "{f}");
    let segs = f["segments"].as_array().unwrap();
    assert_eq!(segs.len(), 1, "{f}");
    assert_eq!(segs[0]["ended_at"], "2026-11-03T10:10:00Z", "{f}");
}

#[tokio::test]
async fn the_milk_stash_is_off_while_pumping_is() {
    let Some(t) = setup().await else { return };
    let c = login(&t, "admin", ADMIN_PW).await;
    let (_, st) = call(&t, &c, "GET", "/api/v1/settings", None).await;
    let mut features = st["features"].clone();
    features["pumping"] = json!(false);
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({"features": features})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    let (s, v) = call(&t, &c, "GET", "/api/v1/milk-stash", None).await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (404, Some("feature_disabled")),
        "{v}"
    );
    let (s, _) = call(
        &t,
        &c,
        "POST",
        "/api/v1/milk-stash/adjust",
        Some(json!({"delta_ml": 100, "reason": "x"})),
    )
    .await;
    assert_eq!(s, 404);
}

#[tokio::test]
async fn household_settings_edits_conflict_like_records_do() {
    let Some(t) = setup().await else { return };
    let c = login(&t, "admin", ADMIN_PW).await;
    let (_, st) = call(&t, &c, "GET", "/api/v1/settings", None).await;
    let seen = st["updated_at"].clone();
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({"updated_at": seen, "night_start": "20:00"})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    // A second admin, still looking at the old settings.
    let (s, v) = call(
        &t,
        &c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({"updated_at": seen, "night_end": "06:00"})),
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (409, Some("edit_conflict")),
        "{v}"
    );
    assert_eq!(
        v["error"]["details"]["current"]["night_start"], "20:00",
        "{v}"
    );
}

#[tokio::test]
async fn a_link_must_parse_as_a_url() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    for bad in ["https://[x", "http://exa mple.com", "https://:80"] {
        let (s, v) = call(
            &t,
            &c,
            "POST",
            format!("/api/v1/children/{kid}/documents"),
            Some(json!({"title": "Clinic", "url": bad})),
        )
        .await;
        assert_eq!(s, 422, "{bad}: {v}");
    }
    let (s, v) = call(
        &t,
        &c,
        "POST",
        format!("/api/v1/children/{kid}/documents"),
        Some(json!({"title": "Clinic", "url": "https://clinic.example/results?id=4"})),
    )
    .await;
    assert_eq!(s, 201, "{v}");
}

#[tokio::test]
async fn a_preterm_childs_chart_stays_labelled_corrected_after_two_years() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    as_owner(
        &t,
        "UPDATE children SET born_at = '2024-01-01T12:00:00Z', gestational_age_days = 224 WHERE id = $1",
        &kid,
    )
    .await;
    let (s, v) = call(
        &t,
        &c,
        "POST",
        "/api/v1/measurements",
        Some(json!({"child_id": kid, "measured_at": "2024-06-01T12:00:00Z", "type": "weight_g", "value": 5200, "source": "doctor"})),
    )
    .await;
    assert_eq!(s, 201, "{v}");
    let (s, p) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/measurements/percentiles?child_id={kid}"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{p}");
    let pt = &p["series"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["type"] == "weight_g")
        .unwrap()["points"][0];
    assert!(
        pt["reading_age_days"].as_i64() < pt["age_days"].as_i64(),
        "{pt}"
    );
    // The point is plotted at corrected age, so the chart says so.
    assert_eq!(p["corrected"], true, "{p}");
}

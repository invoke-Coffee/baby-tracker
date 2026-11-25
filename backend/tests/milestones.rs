//! Iteration 14: milestones (CDC checklists), corrected age and marks.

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

async fn turn_on(t: &T, c: &str) {
    let (s, b) = call(
        t,
        c,
        "PATCH",
        "/api/v1/settings",
        Some(json!({"features": {"milk_stash": true, "medications": true, "milestones": true}})),
    )
    .await;
    assert_eq!(s, 200, "{b}");
}

/// Noon, `n` calendar days ago in the household's time zone (the default,
/// America/Toronto). Not `now - n × 24 h`: near midnight, with a DST change in
/// between, that lands on the neighbouring day and ages come out one off.
fn days_ago(n: i64) -> String {
    let tz = jiff::tz::TimeZone::get("America/Toronto").unwrap();
    let today = jiff::Timestamp::now().to_zoned_datetime(tz.clone()).date();
    let day = today.checked_sub(jiff::Span::new().days(n)).unwrap();
    day.at(12, 0, 0, 0)
        .to_zoned_datetime(tz)
        .unwrap()
        .timestamp()
        .to_string()
}

#[tokio::test]
async fn marks_and_the_checklist_due_now() {
    let Some(t) = setup().await else { return };
    let (c, _) = with_child(&t).await;
    // Off by default.
    let (s, b) = call(&t, &c, "GET", "/api/v1/milestones", None).await;
    assert_eq!(
        (s, b["error"]["code"].as_str()),
        (404, Some("feature_disabled"))
    );
    turn_on(&t, &c).await;

    let (s, list) = call(&t, &c, "GET", "/api/v1/milestones", None).await;
    assert_eq!(s, 200);
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 127);
    assert_eq!(
        (
            list[0]["typical_age_months"].as_i64(),
            list[0]["category"].as_str()
        ),
        (Some(2), Some("social"))
    );
    assert_eq!(list.last().unwrap()["typical_age_months"], 36);

    // A full-term baby, 140 days old: the 4-month checklist is due, 6 months is next.
    let (s, kid) = call(
        &t,
        &c,
        "POST",
        "/api/v1/children",
        Some(json!({"name": "Ash", "born_at": days_ago(140), "gestational_age_days": 276, "sex": "male"})),
    )
    .await;
    assert_eq!(s, 201, "{kid}");
    let kid = kid["id"].as_str().unwrap();
    let (s, m) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/milestones"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{m}");
    assert_eq!(
        (
            m["age_months"].as_i64(),
            m["current"].as_i64(),
            m["next"].as_i64()
        ),
        (Some(4), Some(4), Some(6))
    );
    assert!(m["corrected_age_days"].is_null());
    assert!(m["source"].as_str().unwrap().starts_with("CDC"));
    let laughs = m["milestones"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["description"] == "Laughs")
        .unwrap();
    let id = laughs["id"].as_str().unwrap();
    assert!(laughs["achieved_on"].is_null());

    let today = m["today"].as_str().unwrap().to_owned();
    let born = m["born_on"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/children/{kid}/milestones/{id}");
    let (s, _) = call(
        &t,
        &c,
        "PUT",
        &path,
        Some(json!({"achieved_on": today, "note": " big belly laugh "})),
    )
    .await;
    assert_eq!(s, 204);
    let (_, m) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/milestones"),
        None,
    )
    .await;
    let laughs = m["milestones"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .unwrap();
    assert_eq!(
        (laughs["achieved_on"].as_str(), laughs["note"].as_str()),
        (Some(today.as_str()), Some("big belly laugh"))
    );

    // Change the date; the birth date itself is allowed.
    let (s, _) = call(&t, &c, "PUT", &path, Some(json!({"achieved_on": born}))).await;
    assert_eq!(s, 204);
    // Not before birth, not in the future, a real date.
    let day_before = born
        .parse::<jiff::civil::Date>()
        .unwrap()
        .yesterday()
        .unwrap()
        .to_string();
    let tomorrow = today
        .parse::<jiff::civil::Date>()
        .unwrap()
        .tomorrow()
        .unwrap()
        .to_string();
    for bad in [day_before.as_str(), tomorrow.as_str(), "2027-02-30", "soon"] {
        let (s, b) = call(&t, &c, "PUT", &path, Some(json!({"achieved_on": bad}))).await;
        assert_eq!(
            (
                s,
                b["error"]["details"]["fields"]["achieved_on"].is_string()
            ),
            (422, true),
            "{bad}"
        );
    }
    let (s, _) = call(
        &t,
        &c,
        "PUT",
        format!("/api/v1/children/{kid}/milestones/{}", uuid::Uuid::new_v4()),
        Some(json!({"achieved_on": today})),
    )
    .await;
    assert_eq!(s, 404);

    // Remove the mark: the history keeps it.
    let (s, _) = call(&t, &c, "DELETE", &path, None).await;
    assert_eq!(s, 204);
    let (s, _) = call(&t, &c, "DELETE", &path, None).await;
    assert_eq!(s, 404);
    let ops: Vec<String> = sqlx::query_scalar(
        "SELECT operation FROM record_history WHERE table_name = 'child_milestones' ORDER BY id",
    )
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(ops, ["update", "delete"]);
}

#[tokio::test]
async fn a_baby_born_early_uses_the_corrected_age() {
    let Some(t) = setup().await else { return };
    let (c, _) = with_child(&t).await;
    turn_on(&t, &c).await;
    // Born at 32 weeks (eight weeks early), 120 days ago: corrected, 64 days (2 months).
    let (_, kid) = call(
        &t,
        &c,
        "POST",
        "/api/v1/children",
        Some(json!({"name": "Wren", "born_at": days_ago(120), "gestational_age_days": 224, "sex": "female"})),
    )
    .await;
    let kid = kid["id"].as_str().unwrap();
    let (s, m) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/milestones"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{m}");
    assert_eq!(
        (m["age_days"].as_i64(), m["corrected_age_days"].as_i64()),
        (Some(120), Some(64))
    );
    assert_eq!(
        (
            m["age_months"].as_i64(),
            m["current"].as_i64(),
            m["next"].as_i64()
        ),
        (Some(2), Some(2), Some(4))
    );
}

#[tokio::test]
async fn reseeding_keeps_marks_on_retired_items_and_they_export() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    turn_on(&t, &c).await;
    let (_, m) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/milestones"),
        None,
    )
    .await;
    let first = m["milestones"][0].clone();
    let (s, _) = call(
        &t,
        &c,
        "PUT",
        format!(
            "/api/v1/children/{kid}/milestones/{}",
            first["id"].as_str().unwrap()
        ),
        Some(json!({"achieved_on": m["born_on"], "note": "Zoë, \"first\" smile"})),
    )
    .await;
    assert_eq!(s, 204);

    // The same file again changes nothing.
    let json = include_str!("../../data/milestones.json");
    assert_eq!(
        baby_tracker::db::milestones::seed(&t.pool, json)
            .await
            .unwrap(),
        0
    );
    // A file without the first item retires it; the mark still shows, other retired items don't.
    let mut doc: Value = serde_json::from_str(json).unwrap();
    doc["items"].as_array_mut().unwrap().drain(0..2);
    assert_eq!(
        baby_tracker::db::milestones::seed(&t.pool, &doc.to_string())
            .await
            .unwrap(),
        2 + 125,
        "two retired, 125 re-sorted"
    );
    let (_, list) = call(&t, &c, "GET", "/api/v1/milestones", None).await;
    assert_eq!(list.as_array().unwrap().len(), 125);
    let (_, m) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/milestones"),
        None,
    )
    .await;
    assert_eq!(m["milestones"].as_array().unwrap().len(), 126);
    assert_eq!(m["milestones"][0]["id"], first["id"]);

    // The mark is in the export.
    let (s, j) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/export?format=json"),
        None,
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(j["milestones"][0]["milestone"], first["description"]);
    assert_eq!(j["milestones"][0]["note"], "Zoë, \"first\" smile");
}

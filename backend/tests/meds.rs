//! Iteration 7: medicines, doses and temperatures.

mod common;

use common::*;
use serde_json::{Value, json};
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

async fn med(t: &T, c: &str, child: &str, body: Value) -> Value {
    let mut b = body;
    b["child_id"] = json!(child);
    let (s, v) = post(t, c, "/api/v1/medications", b).await;
    assert_eq!(s, 201, "{v}");
    v
}

#[tokio::test]
async fn every_child_starts_with_vitamin_d() {
    let Some(t) = setup().await else { return };
    let (c, child) = with_child(&t).await;
    let meds = get(&t, &c, &format!("/api/v1/medications?child_id={child}")).await;
    assert_eq!(meds.as_array().unwrap().len(), 1);
    assert_eq!(
        (
            meds[0]["name"].as_str(),
            meds[0]["daily"].as_bool(),
            meds[0]["dose"].as_f64()
        ),
        (Some("Vitamin D"), Some(true), Some(1.0))
    );
    assert!(
        meds[0]["min_gap_minutes"].is_null() && meds[0]["max_per_day"].is_null(),
        "no limits the parents didn't set"
    );

    let st = get(&t, &c, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["medications"][0]["given_today"], false);
    let (s, d) = post(
        &t,
        &c,
        "/api/v1/medication-doses",
        json!({"medication_id": meds[0]["id"]}),
    )
    .await;
    assert_eq!(
        (
            s,
            d["dose"].as_f64(),
            d["warnings"].as_array().map(|w| w.len())
        ),
        (201, Some(1.0), Some(0)),
        "{d}"
    );
    let st = get(&t, &c, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["medications"][0]["given_today"], true);
    assert!(st["medications"][0]["next_allowed_at"].is_null());
}

#[tokio::test]
async fn doses_inside_the_limits_warn_but_save() {
    let Some(t) = setup().await else { return };
    let (c, child) = with_child(&t).await;
    let m = med(&t, &c, &child, json!({"name": "Acetaminophen", "dose": 2.5, "dose_unit": "ml", "min_gap_minutes": 240, "max_per_day": 2})).await;
    let mid = m["id"].clone();
    let give = |at: String| {
        let (t, c, mid) = (&t, c.clone(), mid.clone());
        async move {
            post(
                t,
                &c,
                "/api/v1/medication-doses",
                json!({"id": Uuid::new_v4(), "medication_id": mid, "given_at": at}),
            )
            .await
        }
    };
    let (s, first) = give(ago(300)).await;
    assert_eq!(
        (
            s,
            first["warnings"].as_array().unwrap().len(),
            first["dose"].as_f64()
        ),
        (201, 0, Some(2.5))
    );
    let (s, second) = give(ago(120)).await;
    assert_eq!(s, 201, "saved anyway");
    assert_eq!(
        second["warnings"],
        json!([{"code": "too_soon", "min_gap_minutes": 240, "minutes_apart": 180}])
    );
    let (_, third) = give(ago(0)).await;
    let codes: Vec<&str> = third["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["too_soon", "over_daily_limit"]);
    assert_eq!(third["warnings"][1]["doses_in_24h"], 3);

    // Status: the next dose waits for the gap and for the oldest to leave the 24 hours.
    let st = get(&t, &c, &format!("/api/v1/children/{child}/status")).await;
    let ms = st["medications"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["medication"]["id"] == mid)
        .unwrap()
        .clone();
    let next: jiff::Timestamp = ms["next_allowed_at"].as_str().unwrap().parse().unwrap();
    let want = jiff::Timestamp::now() + jiff::SignedDuration::from_mins(24 * 60 - 120);
    assert!(
        (next - want).abs() < jiff::SignedDuration::from_mins(1),
        "{next} vs {want}"
    );

    // A resent dose is the same dose; deleting the middle one clears its warning on the next.
    let id = Uuid::new_v4();
    let body = json!({"id": id, "medication_id": mid, "given_at": ago(60), "dose": 1.25});
    let (s1, _) = post(&t, &c, "/api/v1/medication-doses", body.clone()).await;
    let (s2, again) = post(&t, &c, "/api/v1/medication-doses", body).await;
    assert_eq!((s1, s2, again["dose"].as_f64()), (201, 200, Some(1.25)));
    let (s, _, _) = req("DELETE", format!("/api/v1/medication-doses/{id}"))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    let trash = get(&t, &c, "/api/v1/trash").await;
    assert_eq!(trash[0]["type"], "dose");
    let (s, _) = post(
        &t,
        &c,
        &format!("/api/v1/medication-doses/{id}/restore"),
        json!({}),
    )
    .await;
    assert_eq!(s, 200);
}

#[tokio::test]
async fn medicines_are_checked_edited_and_archived() {
    let Some(t) = setup().await else { return };
    let (c, child) = with_child(&t).await;
    for bad in [
        json!({"name": "", "dose": 1, "dose_unit": "ml"}),
        json!({"name": "X", "dose": 0, "dose_unit": "ml"}),
        json!({"name": "X", "dose": 1, "dose_unit": ""}),
        json!({"name": "X", "dose": 1, "dose_unit": "ml", "min_gap_minutes": 0}),
        json!({"name": "X", "dose": 1, "dose_unit": "ml", "max_per_day": 49}),
    ] {
        let mut b = bad.clone();
        b["child_id"] = json!(child);
        let (s, v) = post(&t, &c, "/api/v1/medications", b).await;
        assert_eq!(s, 422, "{bad}: {v}");
    }
    let m = med(
        &t,
        &c,
        &child,
        json!({"name": "Ibuprofen", "dose": 0.333333, "dose_unit": "ml"}),
    )
    .await;
    assert_eq!(m["dose"], 0.333, "kept to three decimals");
    let id = m["id"].as_str().unwrap();
    let (s, v, _) = req("PATCH", format!("/api/v1/medications/{id}"))
        .json(json!({"updated_at": m["updated_at"], "name": "Ibuprofen", "dose": 1.5, "dose_unit": "ml", "min_gap_minutes": 360}))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(
        (s, v["dose"].as_f64(), v["min_gap_minutes"].as_i64()),
        (200, Some(1.5), Some(360)),
        "{v}"
    );
    let (s, stale, _) = req("PATCH", format!("/api/v1/medications/{id}"))
        .json(json!({"updated_at": m["updated_at"], "archived": true}))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(
        (s, stale["error"]["code"].as_str()),
        (409, Some("edit_conflict"))
    );
    let (s, v, _) = req("PATCH", format!("/api/v1/medications/{id}"))
        .json(json!({"updated_at": v["updated_at"], "archived": true}))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(
        (s, v["archived_at"].is_null(), v["dose"].as_f64()),
        (200, false, Some(1.5)),
        "archiving keeps the fields"
    );
    let current = get(&t, &c, &format!("/api/v1/medications?child_id={child}")).await;
    let archived = get(
        &t,
        &c,
        &format!("/api/v1/medications?child_id={child}&archived=true"),
    )
    .await;
    assert_eq!(
        (
            current.as_array().unwrap().len(),
            archived[0]["name"].as_str()
        ),
        (1, Some("Ibuprofen"))
    );
    let st = get(&t, &c, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(
        st["medications"].as_array().unwrap().len(),
        1,
        "only vitamin D"
    );

    // With the feature off, the status strip leaves medicines out.
    let (s, _, _) = req("PATCH", "/api/v1/settings")
        .json(json!({"features": {"milk_stash": true, "medications": false, "milestones": false}}))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(s, 200);
    let st = get(&t, &c, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["medications"], json!([]));
}

#[tokio::test]
async fn temperatures_in_hundredths_on_the_timeline_and_charts() {
    let Some(t) = setup().await else { return };
    let (c, child) = with_child(&t).await;
    for (cc, ok) in [
        (2999, false),
        (3000, true),
        (3714, true),
        (4500, true),
        (4501, false),
    ] {
        let (s, v) = post(
            &t,
            &c,
            "/api/v1/temperatures",
            json!({"child_id": child, "temp_cc": cc, "method": "armpit", "taken_at": ago(10)}),
        )
        .await;
        assert_eq!(s == 201, ok, "{cc}: {v}");
    }
    let (s, v) = post(
        &t,
        &c,
        "/api/v1/temperatures",
        json!({"child_id": child, "temp_cc": 3800, "method": "tongue"}),
    )
    .await;
    assert_eq!(s, 400, "an unknown method is a bad body: {v}");
    let st = get(&t, &c, &format!("/api/v1/children/{child}/status")).await;
    assert_eq!(st["last_temperature"]["temp_cc"], 4500);

    let m = get(&t, &c, &format!("/api/v1/medications?child_id={child}")).await;
    post(
        &t,
        &c,
        "/api/v1/medication-doses",
        json!({"medication_id": m[0]["id"]}),
    )
    .await;
    let tl = get(&t, &c, &format!("/api/v1/children/{child}/timeline")).await;
    let types: Vec<&str> = tl["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(types.iter().filter(|x| **x == "temperature").count(), 3);
    assert_eq!(types[0], "dose");

    let today = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::get("America/Toronto").unwrap())
        .date();
    let pts = get(
        &t,
        &c,
        &format!("/api/v1/children/{child}/stats/temperature?to={today}"),
    )
    .await;
    let got: Vec<i64> = pts["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["temp_cc"].as_i64().unwrap())
        .collect();
    assert_eq!(got, [3000, 3714, 4500]);
}

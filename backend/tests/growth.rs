//! Iteration 8: growth measurements and WHO percentiles.

mod common;

use common::*;
use serde_json::{Value, json};

const TZ: &str = "America/Toronto";

async fn child(t: &T, c: &str, born: &str, ga: i64, sex: &str) -> String {
    let (s, v, _) = req("POST", "/api/v1/children")
        .json(json!({"name": "Kid", "born_at": born, "gestational_age_days": ga, "sex": sex}))
        .cookie(c)
        .send(t)
        .await;
    assert_eq!(s, 201, "{v}");
    v["id"].as_str().unwrap().to_owned()
}

/// The same wall-clock time `days` local days after `born`.
fn after(born: &str, days: i64) -> String {
    let z = born
        .parse::<jiff::Timestamp>()
        .unwrap()
        .to_zoned_datetime(jiff::tz::TimeZone::get(TZ).unwrap());
    z.checked_add(jiff::Span::new().days(days))
        .unwrap()
        .timestamp()
        .to_string()
}

async fn measure(
    t: &T,
    c: &str,
    child: &str,
    at: &str,
    kind: &str,
    value: i64,
    source: &str,
) -> (u16, Value) {
    let (s, v, _) = req("POST", "/api/v1/measurements")
        .json(json!({"child_id": child, "measured_at": at, "type": kind, "value": value, "source": source}))
        .cookie(c)
        .send(t)
        .await;
    (s, v)
}

async fn percentiles(t: &T, c: &str, child: &str) -> Value {
    let (s, v, _) = req(
        "GET",
        format!("/api/v1/measurements/percentiles?child_id={child}"),
    )
    .cookie(c)
    .send(t)
    .await;
    assert_eq!(s, 200, "{v}");
    v
}

fn series<'a>(p: &'a Value, kind: &str) -> &'a Value {
    p["series"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["type"] == kind)
        .unwrap()
}

/// WHO's published value at a percentile, from the test vectors.
fn who(ind: &str, sex: &str, age: i64, pct: i64) -> f64 {
    include_str!("data/who_percentiles.csv")
        .lines()
        .map(|l| l.split(',').collect::<Vec<_>>())
        .find(|f| f[0] == ind && f[1] == sex && f[2] == age.to_string() && f[3] == pct.to_string())
        .unwrap()[4]
        .parse()
        .unwrap()
}

#[tokio::test]
async fn percentiles_match_the_who_tables_for_both_sexes() {
    let Some(t) = setup().await else { return };
    let (c, _) = with_child(&t).await;
    let born = "2026-01-05T17:00:00Z";
    for (sex, ga) in [("female", 280), ("male", 266)] {
        let kid = child(&t, &c, born, ga, sex).await;
        // Birth measurements and some later ones, at WHO's published percentile values.
        let cases = [
            ("weight_g", "weight", 0, 50, 1000.0),
            ("length_mm", "length", 0, 3, 10.0),
            ("head_mm", "head", 0, 97, 10.0),
            ("weight_g", "weight", 183, 85, 1000.0),
            ("length_mm", "length", 183, 15, 10.0),
            ("head_mm", "head", 183, 50, 10.0),
        ];
        for (kind, ind, age, pct, scale) in cases {
            let v = (who(ind, sex, age, pct) * scale).round() as i64;
            let (s, m) = measure(&t, &c, &kid, &after(born, age), kind, v, "doctor").await;
            assert_eq!(s, 201, "{m}");
        }
        let p = percentiles(&t, &c, &kid).await;
        assert_eq!(
            (
                p["sex"].as_str(),
                p["corrected"].as_bool(),
                p["correction_days"].as_i64()
            ),
            (Some(sex), Some(false), Some(0))
        );
        for (kind, ind, age, pct, _) in cases {
            let pt = series(&p, kind)["points"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["age_days"] == age)
                .unwrap()
                .clone();
            let got = pt["percentile"].as_f64().unwrap();
            // Whole millimetres move the percentile up to ~1.6 points near the median
            // (head SD is ~1.3 cm); whole grams barely. The exact match is in domain::growth.
            let tol = if kind == "weight_g" { 0.3 } else { 2.0 };
            assert!(
                (got - pct as f64).abs() <= tol,
                "{sex} {ind} day {age}: {got} vs {pct} ({pt})"
            );
            assert_eq!(pt["reading_age_days"], age);
            let _ = ind;
        }
        // The curves start at birth; the median is WHO's M.
        let w = &series(&p, "weight_g")["bands"][0];
        assert_eq!(w["age_days"], 0);
        assert!(
            (w["p50"].as_f64().unwrap() - who("weight", sex, 0, 50) * 1000.0).abs() <= 0.6,
            "{w}"
        );
        assert!(
            series(&p, "weight_g")["bands"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["age_days"]
                .as_i64()
                .unwrap()
                >= 183 + 61
        );
    }
}

#[tokio::test]
async fn corrected_age_for_a_baby_born_early() {
    let Some(t) = setup().await else { return };
    let (c, _) = with_child(&t).await;
    // Born at 32 weeks (224 days): eight weeks early. Today it's under 24 months old.
    let born = (jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * 200)).to_string();
    let kid = child(&t, &c, &born, 224, "male").await;
    let median44 = (who_median("male", 44) * 1000.0).round() as i64;
    measure(
        &t,
        &c,
        &kid,
        &after(&born, 100),
        "weight_g",
        median44,
        "home",
    )
    .await;
    measure(&t, &c, &kid, &after(&born, 30), "weight_g", 2000, "doctor").await;
    let p = percentiles(&t, &c, &kid).await;
    assert_eq!(
        (p["corrected"].as_bool(), p["correction_days"].as_i64()),
        (Some(true), Some(56))
    );
    let pts = series(&p, "weight_g")["points"].as_array().unwrap().clone();
    // At 100 days old, the percentile is read at 44 days: the median there is the 50th.
    let p100 = pts.iter().find(|x| x["age_days"] == 100).unwrap();
    assert_eq!(p100["reading_age_days"], 44);
    assert!(
        (p100["percentile"].as_f64().unwrap() - 50.0).abs() <= 0.2,
        "{p100}"
    );
    assert_eq!(p100["source"], "home");
    // Before term-equivalent age the WHO curves don't apply.
    let p30 = pts.iter().find(|x| x["age_days"] == 30).unwrap();
    assert_eq!(
        (
            p30["reading_age_days"].as_i64(),
            p30["percentile"].is_null()
        ),
        (Some(-26), true)
    );

    // 37 weeks is term: no correction. One day less is preterm.
    let term = child(&t, &c, &born, 259, "female").await;
    assert_eq!(percentiles(&t, &c, &term).await["corrected"], false);
    let early = child(&t, &c, &born, 258, "female").await;
    let p = percentiles(&t, &c, &early).await;
    assert_eq!(
        (p["corrected"].as_bool(), p["correction_days"].as_i64()),
        (Some(true), Some(22))
    );

    // From 24 months, ages are chronological again.
    let old = (jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * 800)).to_string();
    let toddler = child(&t, &c, &old, 224, "female").await;
    assert_eq!(percentiles(&t, &c, &toddler).await["corrected"], false);
}

fn who_median(sex: &str, age: usize) -> f64 {
    let tsv = include_str!("../../data/who/weianthro.txt");
    let code = if sex == "male" { 1 } else { 2 };
    let f: Vec<&str> = tsv
        .lines()
        .find(|l| l.starts_with(&format!("{code}\t{age}\t")))
        .unwrap()
        .trim()
        .split('\t')
        .collect();
    f[3].parse().unwrap()
}

#[tokio::test]
async fn measurements_are_checked_edited_and_on_the_timeline() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await; // born 2026-11-01T04:30:00Z
    let at = "2026-11-03T15:00:00Z";
    for (kind, v) in [
        ("weight_g", 299),
        ("weight_g", 40001),
        ("length_mm", 199),
        ("head_mm", 601),
    ] {
        let (s, m) = measure(&t, &c, &kid, at, kind, v, "home").await;
        assert_eq!(s, 422, "{kind} {v}: {m}");
    }
    let (s, m) = measure(
        &t,
        &c,
        &kid,
        "2026-10-31T00:00:00Z",
        "weight_g",
        3000,
        "home",
    )
    .await;
    assert_eq!(
        (s, m["error"]["details"]["fields"]["measured_at"].as_str()),
        (422, Some("can't be before the birth")),
        "{m}"
    );
    // The birth weight at the birth time.
    let (s, birth) = measure(
        &t,
        &c,
        &kid,
        "2026-11-01T04:30:00Z",
        "weight_g",
        3400,
        "doctor",
    )
    .await;
    assert_eq!(s, 201, "{birth}");
    let (_, w) = measure(&t, &c, &kid, at, "weight_g", 3300, "home").await;
    measure(&t, &c, &kid, at, "length_mm", 505, "home").await;

    let (s, list, _) = req(
        "GET",
        format!("/api/v1/measurements?child_id={kid}&type=weight_g"),
    )
    .cookie(&c)
    .send(&t)
    .await;
    assert_eq!(
        (
            s,
            list["items"].as_array().unwrap().len(),
            list["items"][0]["value"].as_i64()
        ),
        (200, 2, Some(3300))
    );

    let id = w["id"].as_str().unwrap();
    let (s, e, _) = req("PATCH", format!("/api/v1/measurements/{id}"))
        .json(json!({"updated_at": w["updated_at"], "value": 50000}))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(s, 422, "{e}");
    let (s, e, _) = req("PATCH", format!("/api/v1/measurements/{id}"))
        .json(json!({"updated_at": w["updated_at"], "value": 3350, "source": "doctor"}))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(
        (s, e["value"].as_i64(), e["source"].as_str()),
        (200, Some(3350), Some("doctor")),
        "{e}"
    );

    let (_, tl, _) = req("GET", format!("/api/v1/children/{kid}/timeline"))
        .cookie(&c)
        .send(&t)
        .await;
    let n = tl["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "measurement")
        .count();
    assert_eq!(n, 3);
    let (s, _, _) = req("DELETE", format!("/api/v1/measurements/{id}"))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    let (_, trash, _) = req("GET", "/api/v1/trash").cookie(&c).send(&t).await;
    assert_eq!(trash[0]["type"], "measurement");
    let p = percentiles(&t, &c, &kid).await;
    assert_eq!(
        series(&p, "weight_g")["points"].as_array().unwrap().len(),
        1,
        "deleted ones are left out"
    );
}

//! Iteration 6: the Trends numbers, checked against hand-computed answers.
//!
//! Household time zone America/Toronto, night 19:00-07:00. On 2026-11-01 the
//! clocks go back (02:00 EDT -> 01:00 EST), so that local day is 25 hours;
//! on 2026-03-08 they go forward, so that day is 23 hours.

mod common;

use common::*;
use serde_json::{Value, json};

async fn post(t: &T, c: &str, path: &str, body: Value) -> Value {
    let (s, v, _) = req("POST", path).json(body).cookie(c).send(t).await;
    assert_eq!(s, 201, "{path}: {v}");
    v
}

async fn delete(t: &T, c: &str, path: &str) {
    let (s, _, _) = req("DELETE", path).cookie(c).send(t).await;
    assert_eq!(s, 204);
}

async fn stats(t: &T, c: &str, child: &str, metric: &str, q: &str) -> Vec<Value> {
    let (s, v, _) = req(
        "GET",
        format!("/api/v1/children/{child}/stats/{metric}?{q}"),
    )
    .cookie(c)
    .send(t)
    .await;
    assert_eq!(s, 200, "{metric}: {v}");
    v["items"].as_array().unwrap().clone()
}

/// `[(bucket, a, b, …)]` from items, picking `keys`.
fn rows(items: &[Value], keys: &[&str]) -> Vec<Vec<Value>> {
    items
        .iter()
        .map(|i| {
            std::iter::once(i["bucket"].clone())
                .chain(keys.iter().map(|k| i[*k].clone()))
                .collect()
        })
        .collect()
}

const WEEK: &str = "from=2026-10-29&to=2026-11-04";

async fn fall_week(t: &T) -> (String, String) {
    let (c, child) = born_early(t).await;
    let sleep = |s: &str, e: &str| json!({"child_id": child, "started_at": s, "ended_at": e});
    // S1: Oct 30 21:00 -> Oct 31 05:30 EDT, across midnight: 180 + 330 min.
    post(
        t,
        &c,
        "/api/v1/sleeps",
        sleep("2026-10-31T01:00:00Z", "2026-10-31T09:30:00Z"),
    )
    .await;
    // S2: Oct 31 13:00 -> 14:30 EDT, a nap: 90.
    post(
        t,
        &c,
        "/api/v1/sleeps",
        sleep("2026-10-31T17:00:00Z", "2026-10-31T18:30:00Z"),
    )
    .await;
    // S3: Oct 31 22:00 EDT -> Nov 1 06:00 EST, across midnight and the
    // change: 120 on Oct 31, 420 on Nov 1, 540 in all.
    post(
        t,
        &c,
        "/api/v1/sleeps",
        sleep("2026-11-01T02:00:00Z", "2026-11-01T11:00:00Z"),
    )
    .await;
    // S5: Nov 1 14:00 -> 14:45 EST, a nap: 45.
    post(
        t,
        &c,
        "/api/v1/sleeps",
        sleep("2026-11-01T19:00:00Z", "2026-11-01T19:45:00Z"),
    )
    .await;
    // S4: Nov 2, deleted.
    let s4 = post(
        t,
        &c,
        "/api/v1/sleeps",
        sleep("2026-11-02T18:00:00Z", "2026-11-02T20:00:00Z"),
    )
    .await;
    delete(
        t,
        &c,
        &format!("/api/v1/sleeps/{}", s4["id"].as_str().unwrap()),
    )
    .await;

    let bottle = |at: &str, ml: i32, left: Option<i32>, milk: &str| json!({"child_id": child, "kind": "bottle", "started_at": at, "amount_ml": ml, "leftover_ml": left, "milk_type": milk});
    // F1: Oct 30 08:00 EDT, 120 formula, 30 left: 90 drunk.
    post(
        t,
        &c,
        "/api/v1/feeds",
        bottle("2026-10-30T12:00:00Z", 120, Some(30), "formula"),
    )
    .await;
    // F2: Oct 30 11:00 EDT, breast: L 10 min, a 2 min pause, R 8 min = 18.
    post(t, &c, "/api/v1/feeds", json!({"child_id": child, "kind": "breast",
        "started_at": "2026-10-30T15:00:00Z", "ended_at": "2026-10-30T15:20:00Z", "segments": [
            {"side": "left", "started_at": "2026-10-30T15:00:00Z", "ended_at": "2026-10-30T15:10:00Z"},
            {"side": "right", "started_at": "2026-10-30T15:12:00Z", "ended_at": "2026-10-30T15:20:00Z"}]})).await;
    // F3: Oct 30 14:00 EDT, 60 breast milk.
    post(
        t,
        &c,
        "/api/v1/feeds",
        bottle("2026-10-30T18:00:00Z", 60, None, "breast_milk"),
    )
    .await;
    // F4: Oct 30 16:00 EDT, deleted.
    let f4 = post(
        t,
        &c,
        "/api/v1/feeds",
        bottle("2026-10-30T20:00:00Z", 100, None, "formula"),
    )
    .await;
    delete(
        t,
        &c,
        &format!("/api/v1/feeds/{}", f4["id"].as_str().unwrap()),
    )
    .await;
    // F5: Nov 1 03:00 EST, breast 20 min. 38 h after F3.
    post(
        t,
        &c,
        "/api/v1/feeds",
        json!({"child_id": child, "kind": "breast", "side": "left",
        "started_at": "2026-11-01T08:00:00Z", "ended_at": "2026-11-01T08:20:00Z"}),
    )
    .await;

    let diaper = |at: &str, kind: &str| json!({"child_id": child, "at": at, "kind": kind});
    post(
        t,
        &c,
        "/api/v1/diapers",
        diaper("2026-10-29T14:00:00Z", "wet"),
    )
    .await; // Oct 29 10:00 EDT
    post(
        t,
        &c,
        "/api/v1/diapers",
        diaper("2026-10-30T03:59:00Z", "both"),
    )
    .await; // Oct 29 23:59 EDT
    post(
        t,
        &c,
        "/api/v1/diapers",
        diaper("2026-11-01T06:30:00Z", "dirty"),
    )
    .await; // Nov 1 01:30 EST (the second 01:30)
    post(
        t,
        &c,
        "/api/v1/diapers",
        diaper("2026-11-02T04:30:00Z", "wet"),
    )
    .await; // Nov 1 23:30 EST
    let d5 = post(
        t,
        &c,
        "/api/v1/diapers",
        diaper("2026-11-03T15:00:00Z", "wet"),
    )
    .await;
    delete(
        t,
        &c,
        &format!("/api/v1/diapers/{}", d5["id"].as_str().unwrap()),
    )
    .await;
    (c, child)
}

fn day(d: &str) -> Value {
    json!(d)
}
const DAYS: [&str; 7] = [
    "2026-10-29",
    "2026-10-30",
    "2026-10-31",
    "2026-11-01",
    "2026-11-02",
    "2026-11-03",
    "2026-11-04",
];

#[tokio::test]
async fn sleep_totals_split_at_midnight_across_the_fall_change() {
    let Some(t) = setup().await else { return };
    let (c, child) = fall_week(&t).await;
    let got = rows(
        &stats(&t, &c, &child, "sleep-total", WEEK).await,
        &["nap_minutes", "night_minutes"],
    );
    let want: Vec<Vec<Value>> = [
        (0, 0),
        (0, 180),
        (90, 450),
        (45, 420),
        (0, 0),
        (0, 0),
        (0, 0),
    ]
    .iter()
    .zip(DAYS)
    .map(|((n, ni), d)| vec![day(d), json!(n), json!(ni)])
    .collect();
    assert_eq!(got, want);

    let got = rows(
        &stats(&t, &c, &child, "sleep-longest", WEEK).await,
        &["minutes"],
    );
    let want: Vec<Vec<Value>> = [None, Some(510), Some(540), Some(45), None, None, None]
        .iter()
        .zip(DAYS)
        .map(|(m, d)| vec![day(d), json!(m)])
        .collect();
    assert_eq!(
        got, want,
        "on the start day; S3 is 9 real hours, the deleted S4 is left out"
    );
}

#[tokio::test]
async fn feeds_intake_and_intervals() {
    let Some(t) = setup().await else { return };
    let (c, child) = fall_week(&t).await;
    let got = rows(
        &stats(&t, &c, &child, "intake", WEEK).await,
        &["breast_milk_ml", "formula_ml", "breast_minutes"],
    );
    assert_eq!(
        got[1],
        vec![day("2026-10-30"), json!(60), json!(90), json!(18)],
        "drunk, not prepared; the pause and the deleted bottle don't count"
    );
    assert_eq!(
        got[3],
        vec![day("2026-11-01"), json!(0), json!(0), json!(20)]
    );
    assert!(
        got.iter()
            .enumerate()
            .all(|(i, r)| i == 1 || i == 3 || r[1..] == [json!(0), json!(0), json!(0)])
    );

    let got = rows(
        &stats(&t, &c, &child, "feed-intervals", WEEK).await,
        &["feeds", "average_minutes", "longest_minutes"],
    );
    assert_eq!(
        got[1],
        vec![day("2026-10-30"), json!(3), json!(180), json!(180)]
    );
    assert_eq!(
        got[3],
        vec![day("2026-11-01"), json!(1), json!(2280), json!(2280)],
        "38 h since the last feed, across the change"
    );
    assert_eq!(
        got[2],
        vec![day("2026-10-31"), json!(0), Value::Null, Value::Null]
    );

    let times = stats(&t, &c, &child, "feed-times", WEEK).await;
    let got: Vec<(String, i64, String)> = times
        .iter()
        .map(|f| {
            (
                f["day"].as_str().unwrap().into(),
                f["minute"].as_i64().unwrap(),
                f["kind"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("2026-10-30".into(), 480, "bottle".into()),
            ("2026-10-30".into(), 660, "breast".into()),
            ("2026-10-30".into(), 840, "bottle".into()),
            ("2026-11-01".into(), 180, "breast".into()),
        ]
    );
}

#[tokio::test]
async fn diapers_by_local_day_and_by_week() {
    let Some(t) = setup().await else { return };
    let (c, child) = fall_week(&t).await;
    let got = rows(
        &stats(&t, &c, &child, "diapers", WEEK).await,
        &["wet", "dirty", "total"],
    );
    let want: Vec<Vec<Value>> = [
        (2, 1, 2),
        (0, 0, 0),
        (0, 0, 0),
        (1, 1, 2),
        (0, 0, 0),
        (0, 0, 0),
        (0, 0, 0),
    ]
    .iter()
    .zip(DAYS)
    .map(|((w, d, n), day_)| vec![day(day_), json!(w), json!(d), json!(n)])
    .collect();
    assert_eq!(
        got, want,
        "23:59 is still Oct 29; 23:30 EST on Nov 1 is still Nov 1"
    );

    // Weeks start on Monday: Oct 26 holds Oct 29-Nov 1, Nov 2 the rest.
    let got = rows(
        &stats(&t, &c, &child, "diapers", &format!("{WEEK}&bucket=week")).await,
        &["wet", "dirty", "total"],
    );
    assert_eq!(
        got,
        vec![
            vec![day("2026-10-26"), json!(3), json!(2), json!(4)],
            vec![day("2026-11-02"), json!(0), json!(0), json!(0)],
        ]
    );
    let got = rows(
        &stats(
            &t,
            &c,
            &child,
            "sleep-total",
            &format!("{WEEK}&bucket=week"),
        )
        .await,
        &["nap_minutes", "night_minutes"],
    );
    assert_eq!(got[0], vec![day("2026-10-26"), json!(135), json!(1050)]);
}

#[tokio::test]
async fn the_spring_change_makes_a_23_hour_day() {
    let Some(t) = setup().await else { return };
    let (c, child) = born_early(&t).await;
    // Mar 7 23:00 EST -> Mar 8 07:00 EDT: 7 real hours, 60 + 360.
    post(&t, &c, "/api/v1/sleeps", json!({"child_id": child, "started_at": "2026-03-08T04:00:00Z", "ended_at": "2026-03-08T11:00:00Z"})).await;
    post(
        &t,
        &c,
        "/api/v1/diapers",
        json!({"child_id": child, "at": "2026-03-09T03:30:00Z", "kind": "wet"}),
    )
    .await; // Mar 8 23:30 EDT
    post(
        &t,
        &c,
        "/api/v1/diapers",
        json!({"child_id": child, "at": "2026-03-09T04:10:00Z", "kind": "wet"}),
    )
    .await; // Mar 9 00:10 EDT
    let q = "from=2026-03-07&to=2026-03-09";
    let got = rows(
        &stats(&t, &c, &child, "sleep-total", q).await,
        &["night_minutes"],
    );
    assert_eq!(
        got,
        vec![
            vec![day("2026-03-07"), json!(60)],
            vec![day("2026-03-08"), json!(360)],
            vec![day("2026-03-09"), json!(0)]
        ]
    );
    let got = rows(&stats(&t, &c, &child, "diapers", q).await, &["total"]);
    assert_eq!(
        got,
        vec![
            vec![day("2026-03-07"), json!(0)],
            vec![day("2026-03-08"), json!(1)],
            vec![day("2026-03-09"), json!(1)]
        ]
    );
}

#[tokio::test]
async fn ranges_are_checked() {
    let Some(t) = setup().await else { return };
    let (c, child) = born_early(&t).await;
    // Defaults: the last seven days, ending today.
    let (s, v, _) = req("GET", format!("/api/v1/children/{child}/stats/diapers"))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(
        (
            s,
            v["items"].as_array().unwrap().len(),
            v["time_zone"].as_str()
        ),
        (200, 7, Some("America/Toronto"))
    );
    for q in [
        "from=2026-11-05&to=2026-11-01",
        "from=2020-01-01&to=2026-11-01",
        "from=yesterday",
        "to=2026-13-01",
        "bucket=month",
    ] {
        let (s, v, _) = req("GET", format!("/api/v1/children/{child}/stats/diapers?{q}"))
            .cookie(&c)
            .send(&t)
            .await;
        assert!(s == 422 || s == 400, "{q}: {s} {v}");
    }
    let (s, _, _) = req(
        "GET",
        format!("/api/v1/children/{}/stats/diapers", uuid::Uuid::new_v4()),
    )
    .cookie(&c)
    .send(&t)
    .await;
    assert_eq!(s, 404);
}

#[tokio::test]
async fn pumping_counts_sessions_and_amounts_and_tracks_the_stash() {
    let Some(t) = setup().await else { return };
    let (c, child) = born_early(&t).await;
    let pump = |s: &str, e: &str, amounts: Value| {
        let mut b = json!({"started_at": s, "ended_at": e});
        b.as_object_mut()
            .unwrap()
            .extend(amounts.as_object().unwrap().clone());
        b
    };
    // Oct 30: two sessions, one by side (60 + 50), one as a total (100).
    post(
        &t,
        &c,
        "/api/v1/pumps",
        pump(
            "2026-10-30T10:00:00Z",
            "2026-10-30T10:20:00Z",
            json!({"left_ml": 60, "right_ml": 50}),
        ),
    )
    .await;
    post(
        &t,
        &c,
        "/api/v1/pumps",
        pump(
            "2026-10-30T16:00:00Z",
            "2026-10-30T16:15:00Z",
            json!({"total_ml": 100}),
        ),
    )
    .await;
    // Oct 31 23:30 EDT is still Oct 31 locally (03:30Z on Nov 1).
    post(
        &t,
        &c,
        "/api/v1/pumps",
        pump(
            "2026-11-01T03:30:00Z",
            "2026-11-01T03:50:00Z",
            json!({"left_ml": 40}),
        ),
    )
    .await;
    // A deleted pump doesn't count.
    let gone = post(
        &t,
        &c,
        "/api/v1/pumps",
        pump(
            "2026-11-02T12:00:00Z",
            "2026-11-02T12:10:00Z",
            json!({"total_ml": 500}),
        ),
    )
    .await;
    delete(
        &t,
        &c,
        &format!("/api/v1/pumps/{}", gone["id"].as_str().unwrap()),
    )
    .await;
    // Nov 2: a 90 ml breast-milk bottle comes off the stash; formula doesn't.
    for milk in ["breast_milk", "formula"] {
        post(
            &t,
            &c,
            "/api/v1/feeds",
            json!({"child_id": child, "kind": "bottle", "started_at": "2026-11-02T15:00:00Z", "amount_ml": 90, "milk_type": milk}),
        )
        .await;
    }
    let items = stats(&t, &c, &child, "pumping", WEEK).await;
    assert_eq!(
        rows(
            &items,
            &["sessions", "left_ml", "right_ml", "unsplit_ml", "stash_ml"]
        ),
        [
            ("2026-10-29", 0, 0, 0, 0, 0),
            ("2026-10-30", 2, 60, 50, 100, 210),
            ("2026-10-31", 1, 40, 0, 0, 250),
            ("2026-11-01", 0, 0, 0, 0, 250),
            ("2026-11-02", 0, 0, 0, 0, 160),
            ("2026-11-03", 0, 0, 0, 0, 160),
            ("2026-11-04", 0, 0, 0, 0, 160),
        ]
        .map(|(b, s, l, r, u, st)| vec![
            json!(b),
            json!(s),
            json!(l),
            json!(r),
            json!(u),
            json!(st)
        ])
    );
    // By week: Oct 26 and Nov 2 (Mondays).
    let weeks = stats(&t, &c, &child, "pumping", &format!("{WEEK}&bucket=week")).await;
    assert_eq!(
        rows(&weeks, &["sessions", "stash_ml"]),
        [
            vec![json!("2026-10-26"), json!(3), json!(250)],
            vec![json!("2026-11-02"), json!(0), json!(160)]
        ]
    );
}

#[tokio::test]
async fn intake_has_a_target_from_the_weight() {
    let Some(t) = setup().await else { return };
    let (c, child) = with_child(&t).await;
    // No weight yet: no target.
    let items = stats(&t, &c, &child, "intake", WEEK).await;
    assert!(items.iter().all(|i| i["target_ml"].is_null()), "{items:?}");

    // Born Nov 1 (local). 3.3 kg that day, 3.5 kg on Nov 3.
    for (at, g) in [
        ("2026-11-01T05:00:00Z", 3300),
        ("2026-11-03T17:00:00Z", 3500),
    ] {
        post(
            &t,
            &c,
            "/api/v1/measurements",
            json!({"child_id": child, "measured_at": at, "type": "weight_g", "value": g, "source": "home"}),
        )
        .await;
    }
    let items = stats(&t, &c, &child, "intake", WEEK).await;
    let target: Vec<Value> = items.iter().map(|i| i["target_ml"].clone()).collect();
    // Before birth: none. Then 2.5 fl oz per lb: 3.3 kg, 3.4 kg (between), 3.5 kg.
    assert_eq!(
        &target[..6],
        [
            Value::Null,
            Value::Null,
            Value::Null,
            json!(538),
            json!(554),
            json!(570)
        ]
    );
    // After the last weigh-in, projected along its percentile: a little more.
    let nov4 = target[6].as_i64().unwrap();
    assert!((571..600).contains(&nov4), "{nov4}");

    // By week, the days add up (Nov 2 is a Monday).
    let weeks = stats(&t, &c, &child, "intake", &format!("{WEEK}&bucket=week")).await;
    assert_eq!(weeks[0]["target_ml"], json!(538));
    // (Rounded once for the week, so within 1 ml of the rounded days.)
    let week = weeks[1]["target_ml"].as_i64().unwrap();
    assert!((week - (554 + 570 + nov4)).abs() <= 1, "{week}");
}

/// A child born at the start of 2026, so these fixtures (from March on) come
/// after the birth.
async fn born_early(t: &T) -> (String, String) {
    let (c, child) = with_child(t).await;
    as_owner(
        t,
        "UPDATE children SET born_at = '2026-01-01T00:00:00Z' WHERE id = $1",
        &child,
    )
    .await;
    (c, child)
}

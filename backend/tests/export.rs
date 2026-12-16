//! Iteration 11: export (JSON, and CSV in a zip) and the visit summary.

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

async fn raw(t: &T, c: &str, path: &str) -> (u16, axum::http::HeaderMap, Vec<u8>) {
    let r = Request::builder()
        .uri(path)
        .header(header::COOKIE, c)
        .body(Body::empty())
        .unwrap();
    let (parts, body) = t.router.clone().oneshot(r).await.unwrap().into_parts();
    (
        parts.status.as_u16(),
        parts.headers,
        body.collect().await.unwrap().to_bytes().to_vec(),
    )
}

/// Files in a zip, read from its central directory, with CRCs checked.
fn unzip(z: &[u8]) -> Vec<(String, Vec<u8>)> {
    let u16_at = |i: usize| u16::from_le_bytes([z[i], z[i + 1]]) as usize;
    let u32_at = |i: usize| u32::from_le_bytes([z[i], z[i + 1], z[i + 2], z[i + 3]]);
    let eocd = z.len() - 22;
    assert_eq!(u32_at(eocd), 0x0605_4b50);
    let mut p = u32_at(eocd + 16) as usize;
    (0..u16_at(eocd + 10))
        .map(|_| {
            let (crc, size, nlen, off) = (
                u32_at(p + 16),
                u32_at(p + 20) as usize,
                u16_at(p + 28),
                u32_at(p + 42) as usize,
            );
            let name = String::from_utf8(z[p + 46..p + 46 + nlen].to_vec()).unwrap();
            let start = off + 30 + u16_at(off + 26) + u16_at(off + 28);
            let data = z[start..start + size].to_vec();
            assert_eq!(crc, baby_tracker::domain::zip::crc32(&data), "{name}");
            p += 46 + nlen;
            (name, data)
        })
        .collect()
}

/// RFC 4180 rows (quoted fields may hold commas, quotes and newlines).
fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(ch) = it.next() {
        match (quoted, ch) {
            (true, '"') if it.peek() == Some(&'"') => {
                it.next();
                field.push('"');
            }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut field)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            (false, c) => field.push(c),
        }
    }
    rows
}

const AWKWARD: &str = "Zoë said \"hi\", then\nslept";

#[tokio::test]
async fn export_has_every_live_record_and_survives_awkward_text() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (s, d) = call(&t, &c, "POST", "/api/v1/diapers", Some(json!({"child_id": kid, "at": "2026-11-02T08:15:00Z", "kind": "both", "color": "yellow", "note": AWKWARD}))).await;
    assert_eq!(s, 201, "{d}");
    let (_, gone) = call(
        &t,
        &c,
        "POST",
        "/api/v1/diapers",
        Some(json!({"child_id": kid, "at": "2026-11-02T09:00:00Z", "kind": "wet"})),
    )
    .await;
    call(
        &t,
        &c,
        "DELETE",
        format!("/api/v1/diapers/{}", gone["id"].as_str().unwrap()),
        None,
    )
    .await;
    call(&t, &c, "POST", "/api/v1/feeds", Some(json!({"child_id": kid, "kind": "bottle", "started_at": "2026-11-02T10:00:00Z", "amount_ml": 90, "leftover_ml": 15, "milk_type": "formula"}))).await;
    call(&t, &c, "POST", "/api/v1/temperatures", Some(json!({"child_id": kid, "taken_at": "2026-11-02T11:00:00Z", "temp_cc": 3750, "method": "rectal"}))).await;

    // JSON: one key per table, deleted records left out.
    let (s, h, body) = raw(
        &t,
        &c,
        &format!("/api/v1/children/{kid}/export?format=json"),
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(h[header::CONTENT_TYPE], "application/json");
    assert!(
        h[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .starts_with("attachment; filename=\"baby-tracker-Robin-")
    );
    let j: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(j["about"]["child"]["name"], "Robin");
    assert_eq!(
        j["diapers"].as_array().unwrap().len(),
        1,
        "the deleted one is left out"
    );
    assert_eq!(j["diapers"][0]["note"], AWKWARD);
    assert_eq!(j["feeds"][0]["drunk_ml"], 75);
    assert_eq!(j["temperatures"][0]["celsius"], 37.5);
    for k in [
        "sleeps",
        "pumps",
        "milk_stash_adjustments",
        "medications",
        "doses",
        "measurements",
        "appointments",
        "test_results",
        "documents",
    ] {
        assert!(j[k].is_array(), "{k}");
    }
    assert_eq!(
        j["medications"][0]["name"], "Vitamin D",
        "added for every child"
    );

    // CSV: a zip of one file per table, UTF-8 with a BOM, local times.
    let (s, h, body) = raw(&t, &c, &format!("/api/v1/children/{kid}/export?format=csv")).await;
    assert_eq!(
        (s, h[header::CONTENT_TYPE].to_str().unwrap()),
        (200, "application/zip")
    );
    let files = unzip(&body);
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names[..4],
        ["README.txt", "diapers.csv", "feeds.csv", "sleeps.csv"]
    );
    let diapers = &files.iter().find(|(n, _)| n == "diapers.csv").unwrap().1;
    assert!(diapers.starts_with(&[0xEF, 0xBB, 0xBF]));
    let rows = csv(std::str::from_utf8(&diapers[3..]).unwrap());
    assert_eq!(rows[0], ["time", "kind", "color", "consistency", "note"]);
    assert_eq!(rows.len(), 2);
    // 08:15 UTC is 03:15 in Toronto (EST) on 2026-11-02.
    assert_eq!(
        rows[1],
        ["2026-11-02 03:15 -05:00", "both", "yellow", "", AWKWARD]
    );
    let temps = csv(std::str::from_utf8(
        &files
            .iter()
            .find(|(n, _)| n == "temperatures.csv")
            .unwrap()
            .1[3..],
    )
    .unwrap());
    assert_eq!(temps[1][1..4], ["37.5", "99.5", "rectal"]);

    // Both exports are in the audit log.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'export' AND details->>'child_id' = $1",
    )
    .bind(&kid)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(n, 2);
    let (s, _) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/export?format=xml"),
        None,
    )
    .await;
    assert_eq!(s, 400);
}

#[tokio::test]
async fn the_summary_counts_the_window() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let now = jiff::Timestamp::now();
    let ago = |mins: i64| (now - jiff::SignedDuration::from_mins(mins)).to_string();
    for (m, kind, color) in [
        (60, "wet", None),
        (120, "both", Some("pale")),
        (180, "dirty", Some("yellow")),
        (60 * 30, "wet", None),
    ] {
        let (s, e) = call(
            &t,
            &c,
            "POST",
            "/api/v1/diapers",
            Some(json!({"child_id": kid, "at": ago(m), "kind": kind, "color": color})),
        )
        .await;
        assert_eq!(s, 201, "{e}");
    }
    for (m, amount, leftover, milk) in [
        (90, 100, 20, "breast_milk"),
        (300, 60, 0, "formula"),
        (60 * 26, 120, 0, "formula"),
    ] {
        call(&t, &c, "POST", "/api/v1/feeds", Some(json!({"child_id": kid, "kind": "bottle", "started_at": ago(m), "amount_ml": amount, "leftover_ml": leftover, "milk_type": milk}))).await;
    }
    // A sleep that started before the 24-hour window and ended inside it counts in part.
    let (s, e) = call(&t, &c, "POST", "/api/v1/sleeps", Some(json!({"child_id": kid, "started_at": ago(24 * 60 + 30), "ended_at": ago(24 * 60 - 90)}))).await;
    assert_eq!(s, 201, "{e}");
    call(
        &t,
        &c,
        "POST",
        "/api/v1/temperatures",
        Some(json!({"child_id": kid, "taken_at": ago(45), "temp_cc": 3810, "method": "armpit"})),
    )
    .await;

    let (s, sum) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/summary?hours=24"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{sum}");
    assert_eq!(
        (
            sum["diapers"]["wet"].as_i64(),
            sum["diapers"]["dirty"].as_i64(),
            sum["diapers"]["total"].as_i64()
        ),
        (Some(2), Some(2), Some(3))
    );
    assert_eq!(sum["diapers"]["warning_colors"], json!(["pale"]));
    assert_eq!(
        (
            sum["feeds"]["bottle_count"].as_i64(),
            sum["feeds"]["bottle_drunk_ml"].as_i64()
        ),
        (Some(2), Some(140))
    );
    assert_eq!(
        (
            sum["feeds"]["breast_milk_drunk_ml"].as_i64(),
            sum["feeds"]["formula_drunk_ml"].as_i64()
        ),
        (Some(80), Some(60))
    );
    assert_eq!(sum["feeds"]["longest_gap_minutes"], 210);
    assert_eq!(
        (
            sum["sleep"]["total_minutes"].as_i64(),
            sum["sleep"]["count"].as_i64()
        ),
        (Some(90), Some(1))
    );
    assert_eq!(sum["temperatures"][0]["temp_cc"], 3810);

    let (_, wide) = call(
        &t,
        &c,
        "GET",
        format!("/api/v1/children/{kid}/summary?hours=72"),
        None,
    )
    .await;
    assert_eq!(
        (
            wide["diapers"]["total"].as_i64(),
            wide["feeds"]["bottle_count"].as_i64(),
            wide["sleep"]["total_minutes"].as_i64()
        ),
        (Some(4), Some(3), Some(120))
    );
    for bad in ["12", "73"] {
        let (s, _) = call(
            &t,
            &c,
            "GET",
            format!("/api/v1/children/{kid}/summary?hours={bad}"),
            None,
        )
        .await;
        assert_eq!(s, 422);
    }
}

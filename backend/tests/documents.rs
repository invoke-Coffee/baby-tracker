//! Iteration 10: documents. Uploads are checked by content, images are
//! re-encoded (no EXIF, no GPS), PDFs are served as downloads, all sandboxed.

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::*;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/data/uploads/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// POST a multipart form: text fields, then the file.
async fn upload(
    t: &T,
    c: &str,
    child: &str,
    fields: &[(&str, &str)],
    file: Option<(&str, &str, Vec<u8>)>,
) -> (u16, Value) {
    let b = "----bt-boundary-7d2";
    let mut body = Vec::new();
    for (k, v) in fields {
        body.extend_from_slice(
            format!("--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n")
                .as_bytes(),
        );
    }
    if let Some((name, ctype, bytes)) = file {
        body.extend_from_slice(format!("--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {ctype}\r\n\r\n").as_bytes());
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{b}--\r\n").as_bytes());
    let r = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/children/{child}/documents"))
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, c)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={b}"),
        )
        .body(Body::from(body))
        .unwrap();
    let resp = t.router.clone().oneshot(r).await.unwrap();
    let status = resp.status().as_u16();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// GET a stored file: status, headers we care about, bytes.
async fn fetch(t: &T, c: &str, id: &str) -> (u16, axum::http::HeaderMap, Vec<u8>) {
    let r = Request::builder()
        .uri(format!("/api/v1/documents/{id}/file"))
        .header(header::COOKIE, c)
        .body(Body::empty())
        .unwrap();
    let resp = t.router.clone().oneshot(r).await.unwrap();
    let (parts, body) = resp.into_parts();
    (
        parts.status.as_u16(),
        parts.headers,
        body.collect().await.unwrap().to_bytes().to_vec(),
    )
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[tokio::test]
async fn photos_lose_their_location_and_are_served_inline_and_sandboxed() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let src = fixture("gps.jpg");
    assert!(has(&src, b"Exif\0\0") && has(&src, b"iPhone 15"));
    let (s, d) = upload(
        &t,
        &c,
        &kid,
        &[("title", "Rash, day 3")],
        Some(("IMG_0001.JPG", "image/jpeg", src)),
    )
    .await;
    assert_eq!(s, 201, "{d}");
    assert_eq!(
        (
            d["kind"].as_str(),
            d["mime_type"].as_str(),
            d.get("file_name")
        ),
        (Some("image"), Some("image/jpeg"), None),
        "{d}"
    );
    let (s, h, bytes) = fetch(&t, &c, d["id"].as_str().unwrap()).await;
    assert_eq!(s, 200);
    assert!(
        !has(&bytes, b"Exif") && !has(&bytes, b"iPhone"),
        "EXIF and camera data are gone"
    );
    assert_eq!(bytes.len() as i64, d["size_bytes"].as_i64().unwrap());
    let img = image::load_from_memory(&bytes).unwrap();
    assert_eq!((img.width(), img.height()), (600, 400), "turned upright");
    assert_eq!(h[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert!(
        h[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .starts_with("sandbox")
    );
    assert_eq!(
        h[header::CONTENT_DISPOSITION],
        "inline; filename=\"Rash_ day 3.jpg\""
    );

    // On disk under a random name, not the uploaded one.
    let names: Vec<String> = std::fs::read_dir(&t.state.config.upload_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 1);
    assert!(
        names[0].ends_with(".jpg") && !names[0].contains("IMG"),
        "{names:?}"
    );

    // HEIC from a phone works and loses its metadata too; the title defaults to the file name.
    let (s, h2) = upload(
        &t,
        &c,
        &kid,
        &[],
        Some(("IMG_0002.HEIC", "image/heic", fixture("iphone.heic"))),
    )
    .await;
    assert_eq!(
        (s, h2["title"].as_str(), h2["kind"].as_str()),
        (201, Some("IMG_0002"), Some("image")),
        "{h2}"
    );
    let (_, _, bytes) = fetch(&t, &c, h2["id"].as_str().unwrap()).await;
    assert!(!has(&bytes, b"Exif") && bytes.starts_with(&[0xFF, 0xD8, 0xFF]));

    // PNG too.
    let (s, _) = upload(
        &t,
        &c,
        &kid,
        &[("title", "Chart")],
        Some(("chart.png", "image/png", fixture("small.png"))),
    )
    .await;
    assert_eq!(s, 201);
}

#[tokio::test]
async fn pdfs_download_and_polyglots_and_other_files_are_refused() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let (s, d) = upload(
        &t,
        &c,
        &kid,
        &[("title", "Discharge summary")],
        Some(("summary.pdf", "application/pdf", fixture("ok.pdf"))),
    )
    .await;
    assert_eq!((s, d["kind"].as_str()), (201, Some("pdf")), "{d}");
    let (s, h, bytes) = fetch(&t, &c, d["id"].as_str().unwrap()).await;
    assert_eq!((s, bytes), (200, fixture("ok.pdf")), "kept as uploaded");
    assert_eq!(h[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(
        h[header::CONTENT_DISPOSITION],
        "attachment; filename=\"Discharge summary.pdf\""
    );
    assert!(
        h[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .starts_with("sandbox")
    );

    // A PDF header over an HTML page: refused, whatever it claims to be.
    for ctype in ["application/pdf", "text/html", "image/jpeg"] {
        let (s, e) = upload(
            &t,
            &c,
            &kid,
            &[("title", "x")],
            Some(("report.pdf", ctype, fixture("polyglot.pdf"))),
        )
        .await;
        assert_eq!(s, 422, "{e}");
        assert!(
            e["error"]["details"]["fields"]["file"]
                .as_str()
                .unwrap()
                .contains("HTML"),
            "{e}"
        );
    }
    // Content decides, not the name or type: HTML named .jpg, an SVG, a GIF.
    for (name, bytes) in [
        (
            "photo.jpg",
            b"<html><script>alert(1)</script></html>".to_vec(),
        ),
        (
            "x.svg",
            b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>".to_vec(),
        ),
        ("x.gif", b"GIF89a\x01\0\x01\0\0\0\0;".to_vec()),
    ] {
        let (s, e) = upload(
            &t,
            &c,
            &kid,
            &[("title", "x")],
            Some((name, "image/jpeg", bytes)),
        )
        .await;
        assert_eq!(
            (s, e["error"]["details"]["fields"]["file"].is_string()),
            (422, true),
            "{name}: {e}"
        );
    }
    let (s, _) = upload(&t, &c, &kid, &[("title", "x")], None).await;
    assert_eq!(s, 422, "no file");

    // Over the limit (20 MB): refused before it's decoded or stored.
    let mut big = fixture("ok.pdf");
    big.resize(21 << 20, b' ');
    let (s, e) = upload(
        &t,
        &c,
        &kid,
        &[("title", "big")],
        Some(("big.pdf", "application/pdf", big)),
    )
    .await;
    assert_eq!(
        (s, e["error"]["code"].as_str()),
        (413, Some("too_large")),
        "{e}"
    );
    let stored = std::fs::read_dir(&t.state.config.upload_dir)
        .unwrap()
        .count();
    assert_eq!(stored, 1, "only the good PDF is on disk");
}

#[tokio::test]
async fn links_visits_and_the_trash() {
    let Some(t) = setup().await else { return };
    let (c, kid) = with_child(&t).await;
    let post = |body: Value| {
        let (t, c, kid) = (&t, c.clone(), kid.clone());
        async move {
            let (s, v, _) = req("POST", format!("/api/v1/children/{kid}/documents"))
                .cookie(&c)
                .json(body)
                .send(t)
                .await;
            (s, v)
        }
    };
    for bad in [
        "javascript:alert(1)",
        "data:text/html,hi",
        "ftp://x.org/a",
        "https://",
        "https:///etc/passwd",
        "https://a.org/ b",
    ] {
        let (s, e) = post(json!({"title": "x", "url": bad})).await;
        assert_eq!(
            (s, e["error"]["details"]["fields"]["url"].is_string()),
            (422, true),
            "{bad}: {e}"
        );
    }
    let (s, v, _) = req("POST", "/api/v1/appointments")
        .cookie(&c)
        .json(json!({"child_id": kid, "visited_at": "2026-11-05T14:00:00Z"}))
        .send(&t)
        .await;
    assert_eq!(s, 201);
    let aid = v["id"].as_str().unwrap().to_owned();
    let (s, l) = post(json!({"title": "Hospital portal", "url": "https://portal.example.org/results/123", "appointment_id": aid})).await;
    assert_eq!((s, l["kind"].as_str()), (201, Some("link")), "{l}");
    let (s, ..) = fetch(&t, &c, l["id"].as_str().unwrap()).await;
    assert_eq!(s, 404, "a link has no file");

    let (s, d) = upload(
        &t,
        &c,
        &kid,
        &[("title", "Weight chart"), ("appointment_id", &aid)],
        Some(("w.png", "image/png", fixture("small.png"))),
    )
    .await;
    assert_eq!(s, 201, "{d}");
    let (_, hub, _) = req("GET", format!("/api/v1/appointments/{aid}"))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(hub["documents"].as_array().unwrap().len(), 2);

    // Another child's visit can't be used.
    let (_, other, _) = req("POST", "/api/v1/children")
        .cookie(&c)
        .json(json!({"name": "Sam", "born_at": "2026-11-01T04:30:00Z", "sex": "male"}))
        .send(&t)
        .await;
    let (s, e) = upload(
        &t,
        &c,
        other["id"].as_str().unwrap(),
        &[("title", "x"), ("appointment_id", &aid)],
        Some(("w.png", "image/png", fixture("small.png"))),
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

    // Rename, then delete: the file stops being served, comes back on restore,
    // and goes from disk when the record is purged.
    let id = d["id"].as_str().unwrap().to_owned();
    let (s, r, _) = req("PATCH", format!("/api/v1/documents/{id}"))
        .cookie(&c)
        .json(json!({"updated_at": d["updated_at"], "title": "Weight chart (clinic)"}))
        .send(&t)
        .await;
    assert_eq!(
        (s, r["title"].as_str()),
        (200, Some("Weight chart (clinic)"))
    );
    let (s, ..) = req("DELETE", format!("/api/v1/documents/{id}"))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    assert_eq!(fetch(&t, &c, &id).await.0, 404);
    let (_, trash, _) = req("GET", "/api/v1/trash").cookie(&c).send(&t).await;
    assert_eq!(trash[0]["type"], "document");
    let (s, ..) = req("POST", format!("/api/v1/documents/{id}/restore"))
        .cookie(&c)
        .send(&t)
        .await;
    assert_eq!(s, 200);
    assert_eq!(fetch(&t, &c, &id).await.0, 200);

    let dir = &t.state.config.upload_dir;
    let on_disk = || std::fs::read_dir(dir).unwrap().count();
    assert_eq!(on_disk(), 1);
    req("DELETE", format!("/api/v1/documents/{id}"))
        .cookie(&c)
        .send(&t)
        .await;
    as_owner(
        &t,
        "UPDATE documents SET deleted_at = now() - interval '31 days' WHERE id = $1::uuid",
        &id,
    )
    .await;
    let files: Vec<String> = baby_tracker::db::documents::purge(&t.pool, 30)
        .await
        .unwrap()
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(files.len(), 1);
    baby_tracker::routes::documents::remove_files(dir, files).await;
    assert_eq!(on_disk(), 0);
}

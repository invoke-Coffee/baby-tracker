//! Documents: uploads (PDF, JPEG, PNG, HEIC) and links.

use std::path::{Path as FsPath, PathBuf};

use axum::{
    Extension, Json,
    body::Body,
    extract::{FromRequest, Multipart, Path, Query, Request, State},
    http::{HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use uuid::Uuid;

use super::{
    appointments::check_appointment,
    children::get_child,
    page::{Page, PageQuery, next_cursor},
    record::{self, clean_note, clean_note_change},
};
use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        documents::{Changes, Document, DocumentKind, New},
        present,
        test_results::TestResult,
    },
    domain::upload,
    error::{AppError, ErrorBody, invalid},
    extract::ApiJson,
};

/// One decode at a time: a big HEIC takes a few hundred MB while it's pixels.
static DECODE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateLink {
    pub id: Option<Uuid>,
    pub title: String,
    /// `http` or `https` only. The server never fetches it.
    pub url: String,
    pub appointment_id: Option<Uuid>,
    pub test_result_id: Option<Uuid>,
    pub dated_at: Option<Ts>,
    pub note: Option<String>,
}

/// The multipart form for an upload (for the API docs; sent as `multipart/form-data`).
#[allow(dead_code)]
#[derive(utoipa::ToSchema)]
pub struct UploadForm {
    /// PDF, JPEG, PNG or HEIC, up to `MAX_UPLOAD_MB`. The type is read from the content.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
    pub title: Option<String>,
    pub id: Option<Uuid>,
    pub appointment_id: Option<Uuid>,
    pub test_result_id: Option<Uuid>,
    pub dated_at: Option<Ts>,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateDocument {
    pub updated_at: Ts,
    pub title: Option<String>,
    pub dated_at: Option<Ts>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    pub appointment_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    pub test_result_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct DocQuery {
    pub appointment_id: Option<Uuid>,
    pub test_result_id: Option<Uuid>,
}

fn title(t: &str) -> Result<String, AppError> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > 200 {
        return Err(invalid("title", "1 to 200 characters"));
    }
    Ok(t.to_owned())
}

fn link(u: &str) -> Result<String, AppError> {
    let u = u.trim();
    let lower = u.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    match rest {
        Some(r)
            if !r.is_empty()
                && !r.starts_with('/')
                && u.len() <= 2000
                && !u.chars().any(|c| c.is_whitespace() || c.is_control())
                // Browsers parse it with the WHATWG rules, as the url crate does.
                && url::Url::parse(u).is_ok_and(|p| p.host_str().is_some_and(|h| !h.is_empty())) =>
        {
            Ok(u.to_owned())
        }
        _ => Err(invalid("url", "an http or https link")),
    }
}

async fn check_links(
    state: &AppState,
    child: Uuid,
    appointment: Option<Uuid>,
    result: Option<Uuid>,
) -> Result<(), AppError> {
    if let Some(a) = appointment {
        check_appointment(state, child, a).await?;
    }
    if let Some(r) = result {
        match db::generic::get::<TestResult>(&state.pool, r).await? {
            Some(r) if r.child_id == child && r.deleted_at.is_none() => {}
            _ => {
                return Err(invalid(
                    "test_result_id",
                    "no such test result for this child",
                ));
            }
        }
    }
    Ok(())
}

/// A child's documents, newest first; or those attached to a visit or result.
#[utoipa::path(operation_id = "documents_list", get, path = "/api/v1/children/{id}/documents", params(("id" = Uuid, Path), DocQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<Document>), (status = 404, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(f): Query<DocQuery>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Document>>, AppError> {
    get_child(&state, id).await?;
    if f.appointment_id.is_some() || f.test_result_id.is_some() {
        let items = db::documents::attached(&state.pool, f.appointment_id, f.test_result_id)
            .await?
            .into_iter()
            .filter(|d| d.child_id == id)
            .collect();
        return Ok(Json(Page {
            items,
            next_cursor: None,
        }));
    }
    let limit = q.limit();
    let items =
        db::generic::page::<Document>(&state.pool, Some(id), q.from, q.to, q.before()?, limit)
            .await?;
    let next_cursor = next_cursor(&items, limit, |d| (d.dated_at, d.id));
    Ok(Json(Page { items, next_cursor }))
}

/// Upload a file (`multipart/form-data`, see `UploadForm`) or add a link (JSON, `CreateLink`).
/// Images are re-encoded to JPEG, which removes location and camera data.
#[utoipa::path(operation_id = "documents_create", post, path = "/api/v1/children/{id}/documents", params(("id" = Uuid, Path)),
    request_body(content((UploadForm = "multipart/form-data"), (CreateLink = "application/json"))), security(("session" = [])),
    responses((status = 201, body = Document), (status = 200, body = Document, description = "Already added with this id"),
    (status = 413, body = ErrorBody, description = "too_large"), (status = 422, body = ErrorBody, description = "Not an accepted file, or a bad link"),
    (status = 503, body = ErrorBody, description = "storage_unavailable")))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    req: Request,
) -> Result<(StatusCode, Json<Document>), AppError> {
    let child = get_child(&state, id).await?;
    let multipart = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("multipart/form-data"));
    if !multipart {
        let ApiJson(b) = ApiJson::<CreateLink>::from_request(req, &state).await?;
        check_links(&state, child.id, b.appointment_id, b.test_result_id).await?;
        let n = New {
            id: b.id.unwrap_or_else(Uuid::new_v4),
            child_id: child.id,
            title: title(&b.title)?,
            kind: DocumentKind::Link,
            file: None,
            url: Some(link(&b.url)?),
            appointment_id: b.appointment_id,
            test_result_id: b.test_result_id,
            dated_at: b.dated_at,
            note: clean_note(b.note)?,
        };
        let mut tx = state.pool.begin().await?;
        let res = db::documents::create(&mut tx, me.user.id, n).await?;
        return record::created(tx, res, |d| d.child_id == child.id, || async { Ok(None) }).await;
    }

    let max = state.config.max_upload_bytes;
    let mut mp = Multipart::from_request(req, &state)
        .await
        .map_err(|e| AppError::InvalidBody(e.body_text()))?;
    let (mut file, mut file_name, mut fields) = (
        None::<Vec<u8>>,
        None::<String>,
        std::collections::HashMap::<String, String>::new(),
    );
    while let Some(mut field) = mp.next_field().await.map_err(|e| multipart_error(e, max))? {
        let name = field.name().unwrap_or_default().to_owned();
        if name == "file" {
            file_name = field.file_name().map(str::to_owned);
            let mut buf = Vec::new();
            while let Some(chunk) = field.chunk().await.map_err(|e| multipart_error(e, max))? {
                if buf.len() + chunk.len() > max {
                    return Err(AppError::TooLarge { max_mb: max >> 20 });
                }
                buf.extend_from_slice(&chunk);
            }
            file = Some(buf);
        } else if !name.is_empty() {
            let v = field.text().await.map_err(|e| multipart_error(e, max))?;
            if v.len() > 4000 {
                return Err(AppError::InvalidBody(format!("{name}: too long")));
            }
            fields.insert(name, v);
        }
    }
    let file = file
        .filter(|f| !f.is_empty())
        .ok_or_else(|| invalid("file", "choose a file"))?;
    let uuid = |k: &'static str| {
        fields
            .get(k)
            .filter(|v| !v.is_empty())
            .map(|v| v.parse::<Uuid>().map_err(|_| invalid(k, "not an id")))
            .transpose()
    };
    let (doc_id, appointment_id, test_result_id) = (
        uuid("id")?,
        uuid("appointment_id")?,
        uuid("test_result_id")?,
    );
    let dated_at = fields
        .get("dated_at")
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.parse::<jiff::Timestamp>()
                .map(Ts)
                .map_err(|_| invalid("dated_at", "an RFC 3339 time"))
        })
        .transpose()?;
    // The title defaults to the file's name without its extension.
    let t = fields
        .get("title")
        .cloned()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| {
            file_name.as_deref().map(|n| {
                FsPath::new(n)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(n)
                    .chars()
                    .take(200)
                    .collect()
            })
        });
    let t = title(t.as_deref().unwrap_or(""))?;
    let note = clean_note(fields.get("note").cloned())?;
    check_links(&state, child.id, appointment_id, test_result_id).await?;

    let stored = {
        let _one = DECODE
            .acquire()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        tokio::task::spawn_blocking(move || upload::accept(&file))
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    }
    .map_err(|r| invalid("file", &r.to_string()))?;
    let (ext, mime, kind) = if stored.pdf {
        ("pdf", "application/pdf", DocumentKind::Pdf)
    } else {
        ("jpg", "image/jpeg", DocumentKind::Image)
    };
    let name = format!("{}.{ext}", Uuid::new_v4());
    let path = write_file(&state.config.upload_dir, &name, &stored.bytes).await?;
    let n = New {
        id: doc_id.unwrap_or_else(Uuid::new_v4),
        child_id: child.id,
        title: t,
        kind,
        file: Some((name, mime, stored.bytes.len() as i64)),
        url: None,
        appointment_id,
        test_result_id,
        dated_at,
        note,
    };
    let mut tx = state.pool.begin().await?;
    let res = match db::documents::create(&mut tx, me.user.id, n).await {
        Ok(db::generic::Created::New(d)) => match tx.commit().await {
            Ok(()) => return Ok((StatusCode::CREATED, Json(d))),
            Err(e) => Err(e),
        },
        Ok(other) => Ok(other),
        Err(e) => Err(e),
    };
    // Not stored after all (a retry of an upload that already landed, or an error).
    let _ = tokio::fs::remove_file(&path).await;
    match res {
        Ok(db::generic::Created::Existing(d)) if d.child_id == child.id => {
            Ok((StatusCode::OK, Json(d)))
        }
        Ok(_) => Err(AppError::Conflict {
            code: "id_conflict",
            message: "that id is already used",
        }),
        Err(e) => Err(e.into()),
    }
}

fn multipart_error(e: axum::extract::multipart::MultipartError, max: usize) -> AppError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::TooLarge { max_mb: max >> 20 }
    } else {
        AppError::InvalidBody(e.body_text())
    }
}

/// Write to a temporary name, flush to disk, then rename into place: a crash
/// never leaves half a file under a real name.
async fn write_file(dir: &FsPath, name: &str, bytes: &[u8]) -> Result<PathBuf, AppError> {
    use tokio::io::AsyncWriteExt;
    let storage =
        |e: std::io::Error| AppError::StorageUnavailable(format!("{}: {e}", dir.display()));
    tokio::fs::create_dir_all(dir).await.map_err(storage)?;
    let tmp = dir.join(format!(".tmp-{name}"));
    let path = dir.join(name);
    let mut f = tokio::fs::File::create(&tmp).await.map_err(storage)?;
    f.write_all(bytes).await.map_err(storage)?;
    f.sync_all().await.map_err(storage)?;
    drop(f);
    tokio::fs::rename(&tmp, &path).await.map_err(storage)?;
    Ok(path)
}

/// The stored file. Images are shown inline; PDFs always download. Every file
/// is sandboxed and never sniffed.
#[utoipa::path(operation_id = "documents_file", get, path = "/api/v1/documents/{id}/file", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, description = "The file", content((Vec<u8> = "image/jpeg"), (Vec<u8> = "application/pdf"))), (status = 404, body = ErrorBody)))]
pub async fn file(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let d = db::generic::get::<Document>(&state.pool, id)
        .await?
        .filter(|d| d.deleted_at.is_none())
        .ok_or(AppError::NotFound)?;
    let (Some(name), Some(mime)) = (&d.file_name, &d.mime_type) else {
        return Err(AppError::NotFound);
    };
    let bytes = match tokio::fs::read(state.config.upload_dir.join(name)).await {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::error!(document = %id, file = %name, "document file is missing");
            return Err(AppError::NotFound);
        }
        Err(e) => return Err(AppError::StorageUnavailable(e.to_string())),
    };
    let ext = if d.kind == DocumentKind::Pdf {
        "pdf"
    } else {
        "jpg"
    };
    // An ASCII file name for the download (the title can be anything).
    let safe: String = d
        .title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " -_.()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(100)
        .collect();
    let disposition = if d.kind == DocumentKind::Pdf {
        "attachment"
    } else {
        "inline"
    };
    let mut r = Response::new(Body::from(bytes));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime).map_err(|e| AppError::Internal(e.to_string()))?,
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "{disposition}; filename=\"{}.{ext}\"",
            safe.trim()
        ))
        .map_err(|e| AppError::Internal(e.to_string()))?,
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "sandbox; default-src 'none'; img-src 'self'; style-src 'unsafe-inline'",
        ),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    h.insert(
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    Ok(r.into_response())
}

#[utoipa::path(operation_id = "documents_get", get, path = "/api/v1/documents/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Document), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Document>, AppError> {
    record::fetch::<Document>(&state, id).await
}

#[utoipa::path(operation_id = "documents_update", patch, path = "/api/v1/documents/{id}", params(("id" = Uuid, Path)), request_body = UpdateDocument,
    security(("session" = [])), responses((status = 200, body = Document), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "edit_conflict, with details.current"), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateDocument>,
) -> Result<Json<Document>, AppError> {
    let d = db::generic::get::<Document>(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    check_links(
        &state,
        d.child_id,
        b.appointment_id.flatten(),
        b.test_result_id.flatten(),
    )
    .await?;
    let c = Changes {
        title: b.title.as_deref().map(title).transpose()?,
        dated_at: b.dated_at,
        appointment_id: b.appointment_id,
        test_result_id: b.test_result_id,
        note: clean_note_change(b.note)?,
    };
    let mut tx = state.pool.begin().await?;
    let d = record::edited(db::documents::update(&mut tx, me.user.id, id, b.updated_at, c).await?)?;
    tx.commit().await?;
    Ok(Json(d))
}

/// Delete a document. The file stays until the record is purged (30 days), so it can be restored.
#[utoipa::path(operation_id = "documents_delete", delete, path = "/api/v1/documents/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    record::delete::<Document>(&state, &me, id).await
}

#[utoipa::path(operation_id = "documents_restore", post, path = "/api/v1/documents/{id}/restore", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Document), (status = 404, body = ErrorBody)))]
pub async fn restore(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Document>, AppError> {
    record::restore::<Document>(&state, &me, id).await
}

/// Remove the files of purged documents, and leftovers of interrupted uploads.
pub async fn remove_files(dir: &FsPath, names: impl IntoIterator<Item = String>) -> usize {
    let mut n = 0;
    for name in names {
        if tokio::fs::remove_file(dir.join(&name)).await.is_ok() {
            n += 1;
        }
    }
    n
}

/// At start: check the upload directory is writable, and clear half-written files.
pub async fn check_storage(dir: &FsPath) -> Result<(), String> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let probe = dir.join(format!(".tmp-probe-{}", Uuid::new_v4()));
    tokio::fs::write(&probe, b"ok")
        .await
        .map_err(|e| format!("{} is not writable: {e}", dir.display()))?;
    let _ = tokio::fs::remove_file(&probe).await;
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            if e.file_name().to_string_lossy().starts_with(".tmp-") {
                let _ = tokio::fs::remove_file(e.path()).await;
            }
        }
    }
    Ok(())
}

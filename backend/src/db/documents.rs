//! Documents: an uploaded PDF or image, or a link, for a child.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record, unchanged},
    records::Op,
};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "document_kind", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Pdf,
    Image,
    Link,
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Document {
    pub id: Uuid,
    pub child_id: Uuid,
    pub title: String,
    pub kind: DocumentKind,
    /// The stored file's name; fetch it from `/api/v1/documents/{id}/file`.
    #[serde(skip)]
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub size_bytes: Option<i64>,
    pub url: Option<String>,
    pub appointment_id: Option<Uuid>,
    pub test_result_id: Option<Uuid>,
    pub dated_at: Ts,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for Document {
    const TABLE: &'static str = "documents";
    const KIND: &'static str = "document";
    const COLS: &'static str = "id, child_id, title, kind, file_name, mime_type, size_bytes, url, appointment_id, test_result_id, dated_at, note, created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "dated_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
    }
    fn at(&self) -> Ts {
        self.dated_at
    }
    fn deleted_at(&self) -> Option<Ts> {
        self.deleted_at
    }
    fn updated_at(&self) -> Ts {
        self.updated_at
    }
}

pub struct New {
    pub id: Uuid,
    pub child_id: Uuid,
    pub title: String,
    pub kind: DocumentKind,
    pub file: Option<(String, &'static str, i64)>,
    pub url: Option<String>,
    pub appointment_id: Option<Uuid>,
    pub test_result_id: Option<Uuid>,
    pub dated_at: Option<Ts>,
    pub note: Option<String>,
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created<Document>> {
    let (file_name, mime, size) = match n.file {
        Some((f, m, s)) => (Some(f), Some(m), Some(s)),
        None => (None, None, None),
    };
    let d: Option<Document> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO documents (id, child_id, title, kind, file_name, mime_type, size_bytes, url, appointment_id, test_result_id, dated_at, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, coalesce($11, now()), $12, $13) ON CONFLICT (id) DO NOTHING RETURNING {}",
        Document::COLS
    )))
    .bind(n.id)
    .bind(n.child_id)
    .bind(&n.title)
    .bind(n.kind)
    .bind(file_name)
    .bind(mime)
    .bind(size)
    .bind(&n.url)
    .bind(n.appointment_id)
    .bind(n.test_result_id)
    .bind(n.dated_at)
    .bind(&n.note)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    match d {
        Some(d) => {
            generic::log(tx, Op::Created, by, None, &d).await?;
            Ok(Created::New(d))
        }
        None => Ok(Created::Existing(
            generic::get(&mut *tx, n.id)
                .await?
                .expect("conflicting row exists"),
        )),
    }
}

#[derive(Default)]
pub struct Changes {
    pub title: Option<String>,
    pub dated_at: Option<Ts>,
    pub appointment_id: Option<Option<Uuid>>,
    pub test_result_id: Option<Option<Uuid>>,
    pub note: Option<Option<String>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<Document>> {
    let Some(before) = generic::lock_live::<Document>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    let mut d = before.clone();
    if let Some(v) = c.title {
        d.title = v;
    }
    if let Some(v) = c.dated_at {
        d.dated_at = v;
    }
    if let Some(v) = c.appointment_id {
        d.appointment_id = v;
    }
    if let Some(v) = c.test_result_id {
        d.test_result_id = v;
    }
    if let Some(v) = c.note {
        d.note = v;
    }
    if unchanged(&before, &d) {
        return Ok(Edit::Done(before));
    }
    let after: Document = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE documents SET title = $2, dated_at = $3, appointment_id = $4, test_result_id = $5, note = $6, updated_at = now()
         WHERE id = $1 RETURNING {}",
        Document::COLS
    )))
    .bind(id)
    .bind(&d.title)
    .bind(d.dated_at)
    .bind(d.appointment_id)
    .bind(d.test_result_id)
    .bind(&d.note)
    .fetch_one(&mut *tx)
    .await?;
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}

/// The live documents attached to a visit, or to a result.
pub async fn attached(
    db: impl PgExecutor<'_>,
    appointment: Option<Uuid>,
    result: Option<Uuid>,
) -> sqlx::Result<Vec<Document>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM documents WHERE deleted_at IS NULL
           AND ($1::uuid IS NULL OR appointment_id = $1) AND ($2::uuid IS NULL OR test_result_id = $2)
         ORDER BY dated_at, id",
        Document::COLS
    )))
    .bind(appointment)
    .bind(result)
    .fetch_all(db)
    .await
}

/// Delete documents deleted long ago; returns their file names so the files can go too.
pub async fn purge(db: impl PgExecutor<'_>, days: i64) -> sqlx::Result<Vec<Option<String>>> {
    sqlx::query_scalar("DELETE FROM documents WHERE deleted_at < now() - make_interval(days => $1::int) RETURNING file_name")
        .bind(days)
        .fetch_all(db)
        .await
}

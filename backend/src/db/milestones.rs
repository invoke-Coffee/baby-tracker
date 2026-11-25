//! Milestones: the reference list (seeded from `data/milestones.json`) and
//! each child's marks.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "milestone_category", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
#[schema(as = MilestoneCategory)]
pub enum Category {
    Social,
    Language,
    Cognitive,
    Movement,
}

/// A reference milestone: most children do it by `typical_age_months`.
#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct Milestone {
    pub id: Uuid,
    pub key: String,
    pub category: Category,
    pub description: String,
    pub typical_age_months: i32,
}

/// A milestone with this child's mark, if any.
#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct ChildMilestone {
    pub id: Uuid,
    pub key: String,
    pub category: Category,
    pub description: String,
    pub typical_age_months: i32,
    /// `YYYY-MM-DD`, when it's marked.
    pub achieved_on: Option<String>,
    pub note: Option<String>,
    #[serde(skip)]
    pub source: Option<String>,
}

/// A mark as `record_history` keeps it.
#[derive(Serialize, FromRow)]
pub struct Mark {
    pub id: Uuid,
    pub child_id: Uuid,
    pub milestone_id: Uuid,
    pub achieved_on: String,
    pub note: Option<String>,
}

const MARK: &str = "id, child_id, milestone_id, achieved_on::text AS achieved_on, note";

#[derive(Deserialize)]
struct SeedFile {
    source: String,
    items: Vec<SeedItem>,
}

#[derive(Deserialize)]
struct SeedItem {
    key: String,
    months: i32,
    category: Category,
    text: String,
}

/// Insert new items, update changed ones, retire ones no longer in the file.
/// Returns how many rows changed.
pub async fn seed(
    pool: &PgPool,
    json: &str,
) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
    let file: SeedFile = serde_json::from_str(json)?;
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('seed:milestones'))")
        .execute(&mut *tx)
        .await?;
    let mut changed = 0;
    for (i, m) in file.items.iter().enumerate() {
        changed += sqlx::query(
            "INSERT INTO milestones (key, category, description, typical_age_months, sort, source)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (key) DO UPDATE SET category = $2, description = $3, typical_age_months = $4,
                 sort = $5, source = $6, retired = false
             WHERE (milestones.category, milestones.description, milestones.typical_age_months,
                    milestones.sort, milestones.source, milestones.retired)
                   IS DISTINCT FROM ($2, $3, $4, $5, $6, false)",
        )
        .bind(&m.key)
        .bind(m.category)
        .bind(&m.text)
        .bind(m.months)
        .bind(i as i32)
        .bind(&file.source)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    let keys: Vec<&str> = file.items.iter().map(|m| m.key.as_str()).collect();
    changed +=
        sqlx::query("UPDATE milestones SET retired = true WHERE NOT retired AND key <> ALL($1)")
            .bind(&keys)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    tx.commit().await?;
    Ok(changed)
}

pub async fn list(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<Milestone>> {
    sqlx::query_as(
        "SELECT id, key, category, description, typical_age_months FROM milestones
         WHERE NOT retired ORDER BY typical_age_months, sort",
    )
    .fetch_all(db)
    .await
}

/// Every current milestone with the child's marks, plus retired ones the child has a mark on.
pub async fn for_child(
    db: impl PgExecutor<'_>,
    child_id: Uuid,
) -> sqlx::Result<Vec<ChildMilestone>> {
    sqlx::query_as(
        "SELECT m.id, m.key, m.category, m.description, m.typical_age_months, m.source,
                cm.achieved_on::text AS achieved_on, cm.note
         FROM milestones m
         LEFT JOIN child_milestones cm ON cm.milestone_id = m.id AND cm.child_id = $1
         WHERE NOT m.retired OR cm.id IS NOT NULL
         ORDER BY m.typical_age_months, m.sort",
    )
    .bind(child_id)
    .fetch_all(db)
    .await
}

/// Whether a current (not retired) milestone has this id.
pub async fn exists(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM milestones WHERE id = $1 AND NOT retired)")
        .bind(id)
        .fetch_one(db)
        .await
}

/// Mark it (or change the date and note). Returns the mark before and after.
pub async fn mark(
    tx: &mut PgConnection,
    child_id: Uuid,
    milestone_id: Uuid,
    achieved_on: &str,
    note: Option<&str>,
    by: Uuid,
) -> sqlx::Result<(Option<Mark>, Mark)> {
    let before: Option<Mark> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {MARK} FROM child_milestones WHERE child_id = $1 AND milestone_id = $2 FOR UPDATE"
    )))
    .bind(child_id)
    .bind(milestone_id)
    .fetch_optional(&mut *tx)
    .await?;
    let after: Mark = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO child_milestones (child_id, milestone_id, achieved_on, note, created_by)
         VALUES ($1, $2, $3::date, $4, $5)
         ON CONFLICT ON CONSTRAINT child_milestones_once
         DO UPDATE SET achieved_on = $3::date, note = $4, updated_at = now()
         RETURNING {MARK}"
    )))
    .bind(child_id)
    .bind(milestone_id)
    .bind(achieved_on)
    .bind(note)
    .bind(by)
    .fetch_one(&mut *tx)
    .await?;
    Ok((before, after))
}

/// Remove the mark. Returns what it was.
pub async fn unmark(
    tx: &mut PgConnection,
    child_id: Uuid,
    milestone_id: Uuid,
) -> sqlx::Result<Option<Mark>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "DELETE FROM child_milestones WHERE child_id = $1 AND milestone_id = $2 RETURNING {MARK}"
    )))
    .bind(child_id)
    .bind(milestone_id)
    .fetch_optional(tx)
    .await
}

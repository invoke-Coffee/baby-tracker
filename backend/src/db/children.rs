use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

use super::Ts;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "sex", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Female,
    Male,
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct Child {
    pub id: Uuid,
    pub name: String,
    /// Birth time, not just the date.
    pub born_at: Ts,
    /// Under 259 (37 weeks) turns on corrected age.
    pub gestational_age_days: Option<i32>,
    pub sex: Sex,
    pub created_at: Ts,
    pub updated_at: Ts,
}

const COLS: &str = "id, name, born_at, gestational_age_days, sex, created_at, updated_at";

pub async fn list(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<Child>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM children WHERE deleted_at IS NULL ORDER BY born_at"
    )))
    .fetch_all(db)
    .await
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Child>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM children WHERE id = $1 AND deleted_at IS NULL"
    )))
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn create(
    db: impl PgExecutor<'_>,
    name: &str,
    born_at: Ts,
    ga: Option<i32>,
    sex: Sex,
) -> sqlx::Result<Child> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO children (name, born_at, gestational_age_days, sex) VALUES ($1, $2, $3, $4) RETURNING {COLS}"
    )))
    .bind(name)
    .bind(born_at)
    .bind(ga)
    .bind(sex)
    .fetch_one(db)
    .await
}

pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    name: Option<&str>,
    born_at: Option<Ts>,
    ga: Option<Option<i32>>,
    sex: Option<Sex>,
) -> sqlx::Result<Option<Child>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE children SET
           name = COALESCE($2, name),
           born_at = COALESCE($3, born_at),
           gestational_age_days = CASE WHEN $4 THEN $5 ELSE gestational_age_days END,
           sex = COALESCE($6, sex),
           updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL RETURNING {COLS}"
    )))
    .bind(id)
    .bind(name)
    .bind(born_at)
    .bind(ga.is_some())
    .bind(ga.flatten())
    .bind(sex)
    .fetch_optional(db)
    .await
}

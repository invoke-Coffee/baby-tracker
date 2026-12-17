use serde::Serialize;
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub is_admin: bool,
    /// Can't sign in; kept so their records still name them.
    pub disabled: bool,
}

const COLS: &str =
    "id, username, display_name, email, is_admin, disabled_at IS NOT NULL AS disabled";

pub async fn count(db: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(db)
        .await
}

pub async fn admin_count(db: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM users WHERE is_admin AND disabled_at IS NULL")
        .fetch_one(db)
        .await
}

pub async fn list(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<User>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM users ORDER BY created_at"
    )))
    .fetch_all(db)
    .await
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<User>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM users WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(db)
    .await
}

/// The user and their password hash, by case-insensitive username.
pub async fn for_login(
    db: impl PgExecutor<'_>,
    username: &str,
) -> sqlx::Result<Option<(User, Option<String>)>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        user: User,
        password_hash: Option<String>,
    }
    let row: Option<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS}, password_hash FROM users WHERE username = lower($1) AND disabled_at IS NULL"
    )))
    .bind(username)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| (r.user, r.password_hash)))
}

pub struct NewUser<'a> {
    pub username: &'a str,
    pub display_name: &'a str,
    pub email: Option<&'a str>,
    pub password_hash: &'a str,
    pub is_admin: bool,
}

pub async fn create(db: impl PgExecutor<'_>, u: NewUser<'_>) -> sqlx::Result<User> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO users (username, display_name, email, password_hash, is_admin)
         VALUES (lower($1), $2, $3, $4, $5) RETURNING {COLS}"
    )))
    .bind(u.username)
    .bind(u.display_name)
    .bind(u.email)
    .bind(u.password_hash)
    .bind(u.is_admin)
    .fetch_one(db)
    .await
}

#[derive(Default)]
pub struct Changes<'a> {
    pub display_name: Option<&'a str>,
    pub email: Option<Option<&'a str>>,
    pub password_hash: Option<&'a str>,
    pub is_admin: Option<bool>,
    pub disabled: Option<bool>,
}

pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    c: Changes<'_>,
) -> sqlx::Result<Option<User>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE users SET
           display_name = COALESCE($2, display_name),
           email = CASE WHEN $3 THEN $4 ELSE email END,
           password_hash = COALESCE($5, password_hash),
           is_admin = COALESCE($6, is_admin),
           disabled_at = CASE WHEN $7 THEN coalesce(disabled_at, now()) WHEN NOT $7 THEN NULL ELSE disabled_at END
         WHERE id = $1 RETURNING {COLS}"
    )))
    .bind(id)
    .bind(c.display_name)
    .bind(c.email.is_some())
    .bind(c.email.flatten())
    .bind(c.password_hash)
    .bind(c.is_admin)
    .bind(c.disabled)
    .fetch_optional(db)
    .await
}

pub async fn password_hash(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await
}

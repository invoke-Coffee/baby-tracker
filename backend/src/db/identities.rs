//! OpenID Connect identities linked to users.

use serde::Serialize;
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

use super::{Ts, users::User};

/// An identity as its owner sees it in Settings.
#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct Identity {
    pub id: Uuid,
    pub issuer: String,
    pub email: Option<String>,
    pub linked_at: Ts,
    pub last_used_at: Option<Ts>,
}

const COLS: &str = "id, issuer, email, linked_at, last_used_at";
const USER: &str =
    "u.id, u.username, u.display_name, u.email, u.is_admin, u.disabled_at IS NOT NULL AS disabled";

pub async fn list(db: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<Vec<Identity>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM user_identities WHERE user_id = $1 ORDER BY linked_at"
    )))
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// The user an identity is linked to.
pub async fn user_for(
    db: impl PgExecutor<'_>,
    issuer: &str,
    subject: &str,
) -> sqlx::Result<Option<User>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {USER} FROM user_identities i JOIN users u ON u.id = i.user_id
         WHERE i.issuer = $1 AND i.subject = $2"
    )))
    .bind(issuer)
    .bind(subject)
    .fetch_optional(db)
    .await
}

/// A user by username, or by email (both case-insensitive).
pub async fn user_by_username(
    db: impl PgExecutor<'_>,
    username: &str,
) -> sqlx::Result<Option<User>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {USER} FROM users u WHERE u.username = lower($1)"
    )))
    .bind(username)
    .fetch_optional(db)
    .await
}

pub async fn user_by_email(db: impl PgExecutor<'_>, email: &str) -> sqlx::Result<Option<User>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {USER} FROM users u WHERE lower(u.email) = lower($1)"
    )))
    .bind(email)
    .fetch_optional(db)
    .await
}

/// Link an identity. `Ok(false)` when it's already linked to someone else.
pub async fn link(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    issuer: &str,
    subject: &str,
    email: Option<&str>,
) -> sqlx::Result<bool> {
    let owner: Uuid = sqlx::query_scalar(
        "INSERT INTO user_identities (user_id, issuer, subject, email) VALUES ($1, $2, $3, $4)
         ON CONFLICT ON CONSTRAINT user_identities_subject DO UPDATE SET email = coalesce($4, user_identities.email)
         RETURNING user_id",
    )
    .bind(user_id)
    .bind(issuer)
    .bind(subject)
    .bind(email)
    .fetch_one(db)
    .await?;
    Ok(owner == user_id)
}

pub async fn used(
    db: impl PgExecutor<'_>,
    issuer: &str,
    subject: &str,
    email: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE user_identities SET last_used_at = now(), email = coalesce($3, email)
         WHERE issuer = $1 AND subject = $2",
    )
    .bind(issuer)
    .bind(subject)
    .bind(email)
    .execute(db)
    .await?;
    Ok(())
}

/// Ways the user can still sign in, apart from identity `except`: a password,
/// a passkey, or another identity.
pub async fn other_ways_in(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    except: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT (SELECT password_hash IS NOT NULL FROM users WHERE id = $1)
             OR EXISTS (SELECT 1 FROM passkeys WHERE user_id = $1)
             OR EXISTS (SELECT 1 FROM user_identities WHERE user_id = $1 AND id <> $2)",
    )
    .bind(user_id)
    .bind(except)
    .fetch_one(db)
    .await
}

pub async fn unlink(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(
        "DELETE FROM user_identities WHERE id = $1 AND user_id = $2 RETURNING issuer",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(db)
    .await
}

/// A new user for an identity, with no password. `None` when the username is taken.
pub async fn create_user(
    db: impl PgExecutor<'_>,
    username: &str,
    display_name: &str,
    email: Option<&str>,
) -> sqlx::Result<Option<User>> {
    sqlx::query_as(
        "INSERT INTO users (username, display_name, email, password_hash, is_admin)
         VALUES (lower($1), $2, $3, NULL, false)
         ON CONFLICT DO NOTHING
         RETURNING id, username, display_name, email, is_admin, false AS disabled",
    )
    .bind(username)
    .bind(display_name)
    .bind(email)
    .fetch_optional(db)
    .await
}

/// The first admin (the oldest admin account): their password always works.
pub async fn is_first_admin(db: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT coalesce((SELECT id FROM users WHERE is_admin ORDER BY created_at, id LIMIT 1) = $1, false)",
    )
    .bind(user_id)
    .fetch_one(db)
    .await
}

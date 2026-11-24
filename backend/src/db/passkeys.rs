//! Passkeys: one row per credential, the webauthn-rs `Passkey` kept as JSON.

use serde::Serialize;
use sqlx::{FromRow, PgExecutor, types::Json};
use uuid::Uuid;
use webauthn_rs::prelude::Passkey;

use super::Ts;

/// A passkey as the owner sees it in Settings. The key itself never leaves the server.
#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub struct PasskeyInfo {
    pub id: Uuid,
    pub name: String,
    pub created_at: Ts,
    pub last_used_at: Option<Ts>,
}

const INFO: &str = "id, name, created_at, last_used_at";

pub async fn list(db: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<Vec<PasskeyInfo>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {INFO} FROM passkeys WHERE user_id = $1 ORDER BY created_at"
    )))
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// The user's credential ids, so the browser won't register the same authenticator twice.
pub async fn credential_ids(db: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<Vec<Vec<u8>>> {
    sqlx::query_scalar("SELECT credential_id FROM passkeys WHERE user_id = $1")
        .bind(user_id)
        .fetch_all(db)
        .await
}

pub async fn create(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    name: &str,
    passkey: &Passkey,
) -> sqlx::Result<PasskeyInfo> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO passkeys (user_id, credential_id, passkey, name) VALUES ($1, $2, $3, $4) RETURNING {INFO}"
    )))
    .bind(user_id)
    .bind(passkey.cred_id().as_slice())
    .bind(Json(passkey))
    .bind(name)
    .fetch_one(db)
    .await
}

/// Whether any user has a passkey with this credential id.
pub async fn exists(db: impl PgExecutor<'_>, credential_id: &[u8]) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM passkeys WHERE credential_id = $1)")
        .bind(credential_id)
        .fetch_one(db)
        .await
}

/// The passkey with this credential id, only if it belongs to `user_id`
/// (the user handle the authenticator returned).
pub async fn find(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    credential_id: &[u8],
) -> sqlx::Result<Option<(Uuid, Passkey)>> {
    let row: Option<(Uuid, Json<Passkey>)> = sqlx::query_as(
        "SELECT id, passkey FROM passkeys WHERE user_id = $1 AND credential_id = $2",
    )
    .bind(user_id)
    .bind(credential_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(id, Json(p))| (id, p)))
}

/// Note a sign-in, saving the key again when its counter or backup state changed.
pub async fn used(
    db: impl PgExecutor<'_>,
    id: Uuid,
    changed: Option<&Passkey>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE passkeys SET last_used_at = now(), passkey = coalesce($2, passkey) WHERE id = $1",
    )
    .bind(id)
    .bind(changed.map(Json))
    .execute(db)
    .await?;
    Ok(())
}

/// Remove one of the user's own passkeys. Returns its name when it existed.
pub async fn delete(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("DELETE FROM passkeys WHERE id = $1 AND user_id = $2 RETURNING name")
        .bind(id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}
